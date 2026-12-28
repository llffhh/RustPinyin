//! The broker's shared state and request handling (C-39, C-47 to C-54). Everything the server threads
//! touch sits behind one mutex, so requests are applied one at a time.

use std::collections::VecDeque;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{SyncSender, TrySendError};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use rpy_core::ipc::{ClientKind, LearnRecordWire, Request, Response};
use rpy_core::{Config, load_config};
use rpy_dict::{Recovery, UserStore, backup_time_of};
use rpy_engine::Script;

use crate::log::Log;
use crate::rules::{
    LearnRateLimiter, kind_allows, loggable_code, record_from_wire, script_from_wire, script_name,
    valid_local_path, write_state_atomic,
};
use crate::section;

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;

/// Per-connection state the dispatcher needs.
pub struct ClientCtx {
    pub kind: ClientKind,
    pub limiter: LearnRateLimiter,
}

/// What the server does after a reply.
pub struct Reply {
    pub response: Response,
    /// True when the connection must be closed after the reply (E-19, Shutdown).
    pub close: bool,
}

fn reply(response: Response) -> Reply {
    Reply {
        response,
        close: false,
    }
}

fn error(code: &str) -> Response {
    Response::Error {
        code: code.to_string(),
    }
}

/// Previous section handles kept briefly so in-flight `OpenFileMappingW` calls do not race with `publish`.
const LAYER_GRACE_KEEP: usize = 2;

/// Maximum bytes `reload_config` reads when snapshotting `config.toml` (64 KiB + 1 sentinel byte).
const CONFIG_SNAP_LIMIT: usize = 64 * 1024 + 1;

/// Maximum bytes `import` reads outside the mutex (50 MiB store cap + 1 sentinel byte so `UserStore::import`
/// still returns `E-09` for oversized files).
const IMPORT_READ_LIMIT: usize = 50 * 1024 * 1024 + 1;

/// Snapshot of `config.toml` used by `reload_config` so `Missing` and `ReadError` never collide.
#[derive(PartialEq, Eq)]
enum ConfigSnapshot {
    Missing,
    Bytes(Vec<u8>),
    ReadError,
}

/// The currently published user layer (C-47).
struct Layer {
    name: String,
    size: u64,
    handle: isize,
}

struct Inner {
    store: UserStore,
    /// The UTC day (seconds / 86400) of the last backup taken for a write (C-33).
    backed_up_day: Option<u64>,
    config: Config,
    config_snap: Option<ConfigSnapshot>,
    config_error: Option<String>,
    script: Script,
    generation: u64,
    layer: Option<Layer>,
    prev_layers: VecDeque<Layer>,
    last_error: Option<String>,
    recovered: Option<String>,
    subscribers: Vec<(u64, SyncSender<Response>)>,
    next_subscriber: u64,
    owner_sid: String,
}

/// The broker state shared by every connection thread.
pub struct Service {
    pub data_dir: PathBuf,
    pub shared_dir: PathBuf,
    pub stop: std::sync::Arc<AtomicBool>,
    log: Log,
    inner: Mutex<Inner>,
}

/// A Tip client's `UserLayerChanged` subscription (C-47). Dropping it removes the subscriber, so the
/// subscription ends on every exit path of the connection, including a failed Welcome write (fix 0004 R4).
pub struct Subscription<'a> {
    service: &'a Service,
    id: u64,
    /// The generation published when the subscription was registered; sent in the Welcome frame.
    pub generation: u64,
}

impl Drop for Subscription<'_> {
    fn drop(&mut self) {
        self.service.unsubscribe(self.id);
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

const SECONDS_PER_DAY: u64 = 86_400;

/// Lists the store's backups and returns the newest time (C-33, `Status.last_backup`).
fn newest_backup(data_dir: &Path) -> Option<u64> {
    std::fs::read_dir(data_dir.join("backup"))
        .ok()?
        .flatten()
        .filter_map(|e| backup_time_of(&e.file_name().to_string_lossy()))
        .max()
}

impl Service {
    /// Opens the store, reads the config and state, and publishes the first layer (C-39, C-40, C-47).
    pub fn open(
        data_dir: &Path,
        shared_dir: &Path,
        stop: std::sync::Arc<AtomicBool>,
    ) -> Result<Service, &'static str> {
        let log = Log::new(&data_dir.join("logs"));
        let (store, report) = UserStore::open(data_dir).map_err(|e| e.code())?;
        let recovered = report.recovered.map(|r| match r {
            Recovery::FromBackup { .. } => "FromBackup".to_string(),
            Recovery::Empty => "Empty".to_string(),
        });
        if let Some(r) = &recovered {
            log.event("store_recovered", r);
        }
        let script = read_state(shared_dir);
        let owner_sid = rpy_core::win::own_identity()
            .map(|i| i.user_sid)
            .map_err(|_| "E-06")?;
        let service = Service {
            data_dir: data_dir.to_path_buf(),
            shared_dir: shared_dir.to_path_buf(),
            stop,
            log,
            inner: Mutex::new(Inner {
                store,
                backed_up_day: newest_backup(data_dir).map(|t| t / SECONDS_PER_DAY),
                config: Config::default(),
                config_snap: None,
                config_error: None,
                script,
                generation: 0,
                layer: None,
                prev_layers: VecDeque::new(),
                last_error: None,
                recovered,
                subscribers: Vec::new(),
                next_subscriber: 1,
                owner_sid,
            }),
        };
        service.reload_config();
        {
            let mut inner = service.lock();
            publish(&mut inner, &service.log)?;
        }
        Ok(service)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        // A poisoned lock means a thread panicked while holding it. The state is still consistent for reads,
        // so keep serving rather than take the whole broker down.
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// The generation most recently published.
    pub fn generation(&self) -> u64 {
        self.lock().generation
    }

    /// Registers a Tip client for `UserLayerChanged` pushes. The generation is read in the same locked step, so
    /// every publish after `Subscription::generation` reaches `tx` (C-47, fix 0004 R1).
    pub fn subscribe(&self, tx: SyncSender<Response>) -> Subscription<'_> {
        let mut inner = self.lock();
        let id = inner.next_subscriber;
        inner.next_subscriber += 1;
        inner.subscribers.push((id, tx));
        Subscription {
            service: self,
            id,
            generation: inner.generation,
        }
    }

    fn unsubscribe(&self, id: u64) {
        self.lock().subscribers.retain(|(s, _)| *s != id);
    }

    /// Re-reads `config.toml` when its contents or state changed (C-38, C-53). A missing file means the
    /// default config. An invalid or unreadable file keeps the last valid config and records its error code.
    pub fn reload_config(&self) {
        let path = self.shared_dir.join("config.toml");
        let snap = match std::fs::File::open(&path) {
            Ok(f) => {
                let mut buf = Vec::new();
                match f.take(CONFIG_SNAP_LIMIT as u64).read_to_end(&mut buf) {
                    Ok(_) => ConfigSnapshot::Bytes(buf),
                    Err(_) => ConfigSnapshot::ReadError,
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => ConfigSnapshot::Missing,
            Err(_) => ConfigSnapshot::ReadError,
        };
        let mut inner = self.lock();
        if inner.config_snap.as_ref() == Some(&snap) {
            return;
        }
        match load_config(&path) {
            Ok(c) => {
                inner.config = c;
                if inner.config_error.take().is_some() {
                    self.log.event("config_ok", "");
                }
            }
            Err(e) => {
                let code = e.code().to_string();
                if inner.config_error.as_deref() != Some(code.as_str()) {
                    self.log.event("config_error", &format!("code={code}"));
                }
                inner.config_error = Some(code);
            }
        }
        inner.config_snap = Some(snap);
    }

    /// Records an event in the broker log.
    pub fn log_event(&self, event: &str, detail: &str) {
        self.log.event(event, detail);
    }

    /// Ends every published section (shutdown).
    pub fn close_layers(&self) {
        let mut inner = self.lock();
        if let Some(l) = inner.layer.take() {
            section::close(l.handle);
        }
        while let Some(l) = inner.prev_layers.pop_front() {
            section::close(l.handle);
        }
    }

    /// The dispatcher: applies one request from a client of `ctx.kind` (C-48, C-49).
    pub fn dispatch(&self, ctx: &mut ClientCtx, req: Request) -> Reply {
        if !kind_allows(ctx.kind, &req) {
            return reply(error("E-18"));
        }
        match req {
            Request::Hello { .. } => reply(error("E-19")),
            Request::Learn { record } => reply(self.learn(ctx, record)),
            Request::Forget { record } => reply(self.forget(record)),
            Request::SetScript { script } => match script_from_wire(&script) {
                Some(s) => reply(self.set_script(s)),
                None => Reply {
                    response: error("E-19"),
                    close: true,
                },
            },
            Request::GetUserLayer => reply(self.user_layer()),
            Request::Export { path } => reply(self.export(&path)),
            Request::Import { path } => reply(self.import(&path)),
            Request::Clear => reply(self.clear()),
            Request::RestoreLatestBackup => reply(self.restore()),
            Request::Status => reply(self.status()),
            Request::Shutdown => {
                self.stop.store(true, Ordering::SeqCst);
                Reply {
                    response: Response::Ok,
                    close: true,
                }
            }
            Request::Diag { code, count } => {
                // INV-13: the client's text never reaches the log. Only an A.11 ID is written, otherwise `invalid`.
                self.log.event(
                    "diag",
                    &format!("code={} count={count}", loggable_code(&code)),
                );
                reply(Response::Ok)
            }
        }
    }

    /// C-33: the first write of each day is preceded by a consistent backup. A failed backup is logged and
    /// does not block the write; the next write tries again.
    fn backup_before_write(&self, inner: &mut Inner) {
        let now = now_secs();
        let day = now / SECONDS_PER_DAY;
        if inner.backed_up_day == Some(day) {
            return;
        }
        match inner.store.backup_now(now) {
            Ok(()) => inner.backed_up_day = Some(day),
            Err(e) => self
                .log
                .event("backup_failed", &format!("code={}", e.code())),
        }
    }

    fn learn(&self, ctx: &mut ClientCtx, record: LearnRecordWire) -> Response {
        if !ctx.limiter.allow(Instant::now()) {
            self.log.event("learn_rate_limited", "code=E-18");
            return error("E-18");
        }
        let mut inner = self.lock();
        if !inner.config.learning {
            return error("E-18");
        }
        let Some(rec) = record_from_wire(&record) else {
            return error("E-12");
        };
        self.backup_before_write(&mut inner);
        if let Err(e) = inner.store.learn(&rec, now_secs()) {
            return self.stored_error(&mut inner, e.code());
        }
        match publish(&mut inner, &self.log) {
            Ok(()) => Response::Ok,
            Err(code) => self.stored_error(&mut inner, code),
        }
    }

    fn forget(&self, record: LearnRecordWire) -> Response {
        let mut inner = self.lock();
        let Some(rec) = record_from_wire(&record) else {
            return error("E-12");
        };
        self.backup_before_write(&mut inner);
        match inner.store.forget(&rec) {
            Ok(_) => match publish(&mut inner, &self.log) {
                Ok(()) => Response::Ok,
                Err(code) => self.stored_error(&mut inner, code),
            },
            Err(e) => self.stored_error(&mut inner, e.code()),
        }
    }

    fn set_script(&self, script: Script) -> Response {
        let mut inner = self.lock();
        match write_state_atomic(&self.shared_dir, script) {
            Ok(()) => {
                inner.script = script;
                Response::Ok
            }
            Err(_) => self.stored_error(&mut inner, "E-06"),
        }
    }

    fn user_layer(&self) -> Response {
        let inner = self.lock();
        match &inner.layer {
            Some(l) => Response::UserLayer {
                generation: inner.generation,
                mapping: l.name.clone(),
                size: l.size,
            },
            None => error("E-06"),
        }
    }

    fn export(&self, path: &str) -> Response {
        if !valid_local_path(path) {
            return error("E-22");
        }
        let target = Path::new(path);
        // SEC-08: reject reparse points (symlinks/junctions) BEFORE creating or truncating anything.
        if is_reparse_point(target) {
            return error("E-22");
        }
        // Serialize under lock, then perform all disk I/O outside `Mutex<Inner>` so slow or failing I/O
        // never stalls other clients (F-10).
        let (buf, entries) = {
            let inner = self.lock();
            let mut buf = Vec::new();
            match inner.store.export(&mut buf) {
                Ok(entries) => (buf, entries),
                Err(_) => return error("E-11"),
            }
        };
        let Some(parent) = target.parent() else {
            return error("E-22");
        };
        let tmp_name = format!(
            ".rpy-export-{}-{}.tmp",
            std::process::id(),
            EXPORT_TMP_SEQ.fetch_add(1, Ordering::Relaxed)
        );
        let tmp_path = parent.join(tmp_name);
        let mut file = match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)
        {
            Ok(f) => f,
            Err(_) => return error("E-11"),
        };
        if !is_local_disk_file(&file) {
            drop(file);
            let _ = std::fs::remove_file(&tmp_path);
            return error("E-22");
        }
        if file.write_all(&buf).and_then(|()| file.flush()).is_err() {
            drop(file);
            let _ = std::fs::remove_file(&tmp_path);
            return error("E-11");
        }
        drop(file);
        // Re-check target is not a reparse point right before replacing it atomically.
        if is_reparse_point(target) {
            let _ = std::fs::remove_file(&tmp_path);
            return error("E-22");
        }
        match replace_file_atomic(&tmp_path, target) {
            Ok(()) => Response::Exported { entries },
            Err(_) => {
                let _ = std::fs::remove_file(&tmp_path);
                error("E-11")
            }
        }
    }

    fn import(&self, path: &str) -> Response {
        if !valid_local_path(path) {
            return error("E-22");
        }
        let target = Path::new(path);
        // SEC-08: reject symlinks/junctions before opening.
        if is_reparse_point(target) {
            return error("E-22");
        }
        // Open, verify local non-remote disk file, and buffer outside `Mutex<Inner>` before taking the daily backup or lock.
        let file = match open_no_reparse(target) {
            Ok(f) => f,
            Err(OpenImportError::Reparse) => return error("E-22"),
            Err(OpenImportError::Io) => return error("E-09"),
        };
        if !is_local_disk_file(&file) {
            return error("E-22");
        }
        let mut bytes = Vec::new();
        if file
            .take(IMPORT_READ_LIMIT as u64)
            .read_to_end(&mut bytes)
            .is_err()
        {
            return error("E-09");
        }
        let mut inner = self.lock();
        self.backup_before_write(&mut inner);
        let mut input = Cursor::new(&bytes);
        match inner.store.import(&mut input) {
            Ok(report) => {
                let first_errors: Vec<(usize, String)> = report
                    .skipped
                    .iter()
                    .take(10)
                    .map(|l| (l.line, l.error.code().to_string()))
                    .collect();
                let resp = Response::Imported {
                    added: report.added,
                    merged: report.merged,
                    skipped: report.skipped.len(),
                    first_errors,
                };
                match publish(&mut inner, &self.log) {
                    Ok(()) => resp,
                    Err(code) => self.stored_error(&mut inner, code),
                }
            }
            Err(e) if e.code() == "E-06" => self.stored_error(&mut inner, e.code()),
            Err(e) => error(e.code()),
        }
    }

    fn clear(&self) -> Response {
        let mut inner = self.lock();
        self.backup_before_write(&mut inner);
        match inner.store.clear() {
            Ok(()) => match publish(&mut inner, &self.log) {
                Ok(()) => Response::Cleared,
                Err(code) => self.stored_error(&mut inner, code),
            },
            Err(e) => self.stored_error(&mut inner, e.code()),
        }
    }

    fn restore(&self) -> Response {
        let mut inner = self.lock();
        match inner.store.restore_latest_backup(now_secs()) {
            Ok(backup_time) => match publish(&mut inner, &self.log) {
                Ok(()) => Response::Restored { backup_time },
                Err(code) => self.stored_error(&mut inner, code),
            },
            Err(e) => self.stored_error(&mut inner, e.code()),
        }
    }

    fn status(&self) -> Response {
        let inner = self.lock();
        match inner.store.len() {
            Ok(entries) => Response::Status {
                entries,
                generation: inner.generation,
                learning: inner.config.learning,
                script: script_name(inner.script).to_string(),
                last_error: inner.last_error.clone(),
                last_backup: newest_backup(&self.data_dir),
                recovered: inner.recovered.clone(),
                config_error: inner.config_error.clone(),
            },
            Err(e) => error(e.code()),
        }
    }

    /// Records the last error code for `Status` and logs it, then returns the error response.
    fn stored_error(&self, inner: &mut Inner, code: &str) -> Response {
        inner.last_error = Some(code.to_string());
        self.log.event("request_failed", &format!("code={code}"));
        error(code)
    }
}

/// Writes the default config when none exists (C-39). Never rewrites an existing file.
pub fn ensure_default_config(shared_dir: &Path) -> Result<(), &'static str> {
    let path = shared_dir.join("config.toml");
    if path.exists() {
        return Ok(());
    }
    std::fs::create_dir_all(shared_dir).map_err(|_| "E-06")?;
    std::fs::write(&path, rpy_core::default_config_text()).map_err(|_| "E-06")
}

/// Reads `state.toml`. A missing or invalid file means Simplified (C-40, E-15).
fn read_state(shared_dir: &Path) -> Script {
    match std::fs::read_to_string(shared_dir.join("state.toml")) {
        Ok(text) => rpy_core::parse_state(&text)
            .map(|s| s.script)
            .unwrap_or(Script::Simplified),
        Err(_) => Script::Simplified,
    }
}

/// How many names `create_layer` tries before it gives up with E-06 (C-47).
const LAYER_NAME_ATTEMPTS: u32 = 3;

/// Creates the section for `generation` and returns its name and handle. A name already in use is never mapped:
/// the next name is tried, up to `LAYER_NAME_ATTEMPTS` times (C-47).
fn create_layer(
    bytes: &[u8],
    owner_sid: &str,
    generation: u64,
) -> Result<(String, isize), &'static str> {
    for _ in 0..LAYER_NAME_ATTEMPTS {
        let name = section::name_for(std::process::id(), generation);
        match section::create(&name, bytes, owner_sid) {
            Ok(handle) => return Ok((name, handle)),
            Err(section::CreateError::NameInUse) => continue,
            Err(e) => return Err(e.code()),
        }
    }
    Err("E-06")
}

static EXPORT_TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

enum OpenImportError {
    Reparse,
    Io,
}

/// Returns true if `path` exists and is a reparse point (symlink or junction) (SEC-08).
#[cfg(windows)]
fn is_reparse_point(path: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_REPARSE_POINT, GetFileAttributesW, INVALID_FILE_ATTRIBUTES,
    };
    use windows::core::PCWSTR;

    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: `wide` is NUL-terminated for the duration of the call.
    let attrs = unsafe { GetFileAttributesW(PCWSTR(wide.as_ptr())) };
    attrs != INVALID_FILE_ATTRIBUTES && (attrs & FILE_ATTRIBUTE_REPARSE_POINT.0) != 0
}

#[cfg(not(windows))]
fn is_reparse_point(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
}

#[cfg(windows)]
fn open_no_reparse(path: &Path) -> Result<std::fs::File, OpenImportError> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
        GetFileInformationByHandle,
    };

    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)
        .map_err(|_| OpenImportError::Io)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: `file` owns the live handle; `info` is valid out memory.
    if unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }.is_err() {
        return Err(OpenImportError::Io);
    }
    if (info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0) != 0 {
        return Err(OpenImportError::Reparse);
    }
    Ok(file)
}

#[cfg(not(windows))]
fn open_no_reparse(path: &Path) -> Result<std::fs::File, OpenImportError> {
    if is_reparse_point(path) {
        return Err(OpenImportError::Reparse);
    }
    std::fs::File::open(path).map_err(|_| OpenImportError::Io)
}

/// Verifies that an opened handle refers to an on-disk file on a local (`DRIVE_FIXED` or `DRIVE_REMOVABLE`)
/// volume, rejecting consoles, pipes, char devices, and mapped SMB/WebDAV network drives (F-10, SEC-08).
#[cfg(windows)]
fn is_local_disk_file(file: &std::fs::File) -> bool {
    use std::os::windows::io::AsRawHandle;

    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{
        FILE_NAME_NORMALIZED, FILE_TYPE_DISK, GetDriveTypeW, GetFileType, GetFinalPathNameByHandleW,
    };
    use windows::core::PCWSTR;

    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;

    let handle = HANDLE(file.as_raw_handle());
    // SAFETY: `file` owns the live OS handle for the duration of the call.
    if unsafe { GetFileType(handle) } != FILE_TYPE_DISK {
        return false;
    }
    let mut buf = vec![0u16; 512];
    // SAFETY: `buf` is valid writable UTF-16 storage.
    let len = unsafe { GetFinalPathNameByHandleW(handle, &mut buf, FILE_NAME_NORMALIZED) };
    if len == 0 || (len as usize) >= buf.len() {
        return false;
    }
    let resolved = String::from_utf16_lossy(&buf[..len as usize]);
    let stripped = resolved.strip_prefix(r"\\?\").unwrap_or(&resolved);
    // Reject UNC / network paths (`\\?\UNC\...` -> `UNC\...`).
    if stripped.starts_with(r"UNC\") || stripped.starts_with(r"\\") {
        return false;
    }
    let bytes = stripped.as_bytes();
    if bytes.len() < 3 || !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' || bytes[2] != b'\\' {
        return false;
    }
    let root: Vec<u16> = format!("{}:\\", bytes[0] as char)
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: `root` is a NUL-terminated drive root like `C:\`.
    let drive_type = unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) };
    drive_type == DRIVE_FIXED || drive_type == DRIVE_REMOVABLE
}

#[cfg(not(windows))]
fn is_local_disk_file(_file: &std::fs::File) -> bool {
    true
}

#[cfg(windows)]
fn replace_file_atomic(tmp: &Path, dst: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Storage::FileSystem::{MOVEFILE_REPLACE_EXISTING, MoveFileExW};
    use windows::core::PCWSTR;

    let src_w: Vec<u16> = tmp
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let dst_w: Vec<u16> = dst
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: both slices are NUL-terminated for the duration of the call.
    unsafe {
        MoveFileExW(
            PCWSTR(src_w.as_ptr()),
            PCWSTR(dst_w.as_ptr()),
            MOVEFILE_REPLACE_EXISTING,
        )
    }
    .map_err(|e| std::io::Error::other(format!("MoveFileExW: {e}")))
}

#[cfg(not(windows))]
fn replace_file_atomic(tmp: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::rename(tmp, dst)
}

/// Compiles the store into a fresh section and announces it (C-47). Previous sections are kept briefly in a
/// small grace ring so in-flight `OpenFileMappingW` calls complete cleanly.
fn publish(inner: &mut Inner, log: &Log) -> Result<(), &'static str> {
    let bytes = inner.store.compile_layer().map_err(|e| e.code())?;
    let next = inner.generation + 1;
    let (name, handle) = create_layer(&bytes, &inner.owner_sid, next)?;
    if let Some(old) = inner.layer.take() {
        inner.prev_layers.push_back(old);
        while inner.prev_layers.len() > LAYER_GRACE_KEEP {
            if let Some(expired) = inner.prev_layers.pop_front() {
                section::close(expired.handle);
            }
        }
    }
    inner.generation = next;
    inner.layer = Some(Layer {
        name,
        size: bytes.len() as u64,
        handle,
    });
    inner.subscribers.retain(|(_, tx)| {
        !matches!(
            tx.try_send(Response::UserLayerChanged { generation: next }),
            Err(TrySendError::Disconnected(_))
        )
    });
    log.event(
        "layer_published",
        &format!("generation={next} bytes={}", bytes.len()),
    );
    Ok(())
}
