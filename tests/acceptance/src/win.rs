//! Windows-only helpers: in-process test broker, raw pipe client, Low-integrity helper
//! processes, PE import reader, registry and elevation checks.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::Duration;

use rpy_core::ipc::{self, Client, ClientKind, Request, Response};

use crate::{must, unique_suffix};

// ---------------------------------------------------------------------------
// Pipe names
// ---------------------------------------------------------------------------

/// A pipe name unique to this test, derived from `default_pipe_name()` so it has the same form.
pub fn unique_pipe_name() -> String {
    format!("{}-acc-{}", ipc::default_pipe_name(), unique_suffix())
}

/// The `\\.\pipe\…` path for a pipe name (accepts either a full path or a bare name).
pub fn pipe_path(name: &str) -> String {
    if name.to_ascii_lowercase().starts_with(r"\\.\pipe\") {
        name.to_string()
    } else {
        format!(r"\\.\pipe\{name}")
    }
}

// ---------------------------------------------------------------------------
// In-process broker
// ---------------------------------------------------------------------------

pub struct TestBroker {
    pub handle: Option<rpy_broker::BrokerHandle>,
    pub root: tempfile::TempDir,
    pub data_dir: PathBuf,
    pub shared_dir: PathBuf,
    pub pipe: String,
}

impl TestBroker {
    /// Directories for a broker that has not been started yet.
    pub fn prepare() -> TestBroker {
        let root = tempfile::tempdir().expect("tempdir");
        let data_dir = root.path().join("data");
        let shared_dir = root.path().join("shared");
        TestBroker {
            handle: None,
            data_dir,
            shared_dir,
            pipe: unique_pipe_name(),
            root,
        }
    }

    pub fn options(&self) -> rpy_broker::BrokerOptions {
        rpy_broker::BrokerOptions {
            data_dir: self.data_dir.clone(),
            shared_dir: self.shared_dir.clone(),
            pipe_name: self.pipe.clone(),
        }
    }

    #[track_caller]
    pub fn start_prepared(mut self) -> TestBroker {
        self.handle = Some(must(rpy_broker::start(self.options()), "rpy_broker::start"));
        self
    }

    #[track_caller]
    pub fn start() -> TestBroker {
        TestBroker::prepare().start_prepared()
    }

    #[track_caller]
    pub fn client(&self, kind: ClientKind) -> Client {
        must(Client::connect(&self.pipe, kind, 5_000), "Client::connect").0
    }

    #[track_caller]
    pub fn tip(&self) -> Client {
        self.client(ClientKind::Tip)
    }

    #[track_caller]
    pub fn ctl(&self) -> Client {
        self.client(ClientKind::Ctl)
    }

    pub fn stop(&mut self) {
        if let Some(h) = self.handle.take() {
            h.shutdown();
        }
    }
}

impl Drop for TestBroker {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            self.stop();
        } else if let Some(h) = self.handle.take() {
            // Best effort while unwinding; never double-panic.
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| h.shutdown()));
        }
    }
}

#[track_caller]
pub fn req(c: &mut Client, r: &Request) -> Response {
    must(c.request(r, 5_000), "Client::request")
}

pub fn wire(text: &str, syllables: &str) -> ipc::LearnRecordWire {
    ipc::LearnRecordWire {
        text: text.into(),
        syllables: syllables.split_whitespace().map(String::from).collect(),
    }
}

#[track_caller]
pub fn status(c: &mut Client) -> Response {
    let r = req(c, &Request::Status);
    assert!(
        matches!(r, Response::Status { .. }),
        "C-53: Status answers Status, got {r:?}"
    );
    r
}

pub fn status_entries(c: &mut Client) -> usize {
    match status(c) {
        Response::Status { entries, .. } => entries,
        _ => unreachable!(),
    }
}

pub fn error_code(r: &Response) -> Option<&str> {
    match r {
        Response::Error { code } => Some(code.as_str()),
        _ => None,
    }
}

/// Polls `f` every 50 ms until it returns true or `timeout` passes.
pub fn wait_until(timeout: Duration, mut f: impl FnMut() -> bool) -> bool {
    let end = std::time::Instant::now() + timeout;
    loop {
        if f() {
            return true;
        }
        if std::time::Instant::now() >= end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

// ---------------------------------------------------------------------------
// Raw pipe client (for malformed or out-of-order frames)
// ---------------------------------------------------------------------------

/// Raw pipe client.
///
/// The pipe is opened for overlapped I/O (`FILE_FLAG_OVERLAPPED`) and every read and write is an
/// overlapped operation on the same handle. A reader thread keeps a read pending at all times;
/// with a synchronous handle that pending `ReadFile` would serialise every later `WriteFile` on
/// the same file object, so no frame after the first reply would ever reach the broker.
pub struct RawPipe {
    file: std::sync::Arc<File>,
    rx: Receiver<std::io::Result<Vec<u8>>>,
}

/// One overlapped transfer on `file`: starts the read or write and waits for it to finish.
/// Returns the number of bytes transferred.
fn overlapped_io(file: &File, buf: OverlappedBuf<'_>) -> std::io::Result<usize> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::{CloseHandle, ERROR_IO_PENDING, HANDLE};
    use windows::Win32::Storage::FileSystem::{ReadFile, WriteFile};
    use windows::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};
    use windows::Win32::System::Threading::CreateEventW;
    use windows::core::PCWSTR;

    let h = HANDLE(file.as_raw_handle());
    let event = unsafe { CreateEventW(None, true, false, PCWSTR::null()) }.map_err(std::io::Error::other)?;
    let mut ov = OVERLAPPED {
        hEvent: event,
        ..Default::default()
    };
    let started = unsafe {
        match buf {
            OverlappedBuf::Read(b) => ReadFile(h, Some(b), None, Some(&mut ov)),
            OverlappedBuf::Write(b) => WriteFile(h, Some(b), None, Some(&mut ov)),
        }
    };
    let result = match started {
        Err(e) if e.code() != ERROR_IO_PENDING.to_hresult() => Err(std::io::Error::other(e)),
        _ => {
            let mut n = 0u32;
            unsafe { GetOverlappedResult(h, &ov, &mut n, true) }
                .map(|()| n as usize)
                .map_err(std::io::Error::other)
        }
    };
    unsafe {
        let _ = CloseHandle(event);
    }
    result
}

enum OverlappedBuf<'a> {
    Read(&'a mut [u8]),
    Write(&'a [u8]),
}

fn overlapped_read_exact(file: &File, mut buf: &mut [u8]) -> std::io::Result<()> {
    while !buf.is_empty() {
        let n = overlapped_io(file, OverlappedBuf::Read(buf))?;
        if n == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        buf = &mut buf[n..];
    }
    Ok(())
}

fn overlapped_write_all(file: &File, mut buf: &[u8]) -> std::io::Result<()> {
    while !buf.is_empty() {
        let n = overlapped_io(file, OverlappedBuf::Write(buf))?;
        if n == 0 {
            return Err(std::io::ErrorKind::WriteZero.into());
        }
        buf = &buf[n..];
    }
    Ok(())
}

impl RawPipe {
    pub fn open(pipe_name: &str) -> std::io::Result<RawPipe> {
        use std::os::windows::fs::OpenOptionsExt;
        use windows::Win32::Storage::FileSystem::FILE_FLAG_OVERLAPPED;
        let path = pipe_path(pipe_name);
        let mut last = None;
        for _ in 0..50 {
            match std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .custom_flags(FILE_FLAG_OVERLAPPED.0)
                .open(&path)
            {
                Ok(f) => {
                    let file = std::sync::Arc::new(f);
                    let r = file.clone();
                    let (tx, rx) = mpsc::channel();
                    std::thread::spawn(move || {
                        loop {
                            let mut len = [0u8; 4];
                            if let Err(e) = overlapped_read_exact(&r, &mut len) {
                                let _ = tx.send(Err(e));
                                return;
                            }
                            let n = u32::from_le_bytes(len) as usize;
                            let mut body = vec![0u8; n.min(2 * 1024 * 1024)];
                            if let Err(e) = overlapped_read_exact(&r, &mut body) {
                                let _ = tx.send(Err(e));
                                return;
                            }
                            let mut frame = len.to_vec();
                            frame.extend_from_slice(&body);
                            if tx.send(Ok(frame)).is_err() {
                                return;
                            }
                        }
                    });
                    return Ok(RawPipe { file, rx });
                }
                Err(e) => {
                    last = Some(e);
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }
        Err(last.unwrap())
    }

    pub fn send_bytes(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        overlapped_write_all(&self.file, bytes)
    }

    #[track_caller]
    pub fn send(&mut self, r: &Request) {
        let f = must(ipc::encode_frame(r), "encode_frame");
        self.send_bytes(&f).expect("write frame");
    }

    /// Next frame: `Some(Ok(response))`, `Some(Err(()))` when the broker disconnected, `None` on timeout.
    pub fn recv(&mut self, timeout: Duration) -> Option<Result<Response, ()>> {
        match self.rx.recv_timeout(timeout) {
            Ok(Ok(frame)) => Some(Ok(must(ipc::decode_frame::<Response>(&frame), "decode_frame"))),
            Ok(Err(_)) | Err(RecvTimeoutError::Disconnected) => Some(Err(())),
            Err(RecvTimeoutError::Timeout) => None,
        }
    }

    /// True when the broker closes the connection within `timeout` (frames before that are drained).
    pub fn disconnected_within(&mut self, timeout: Duration) -> bool {
        let end = std::time::Instant::now() + timeout;
        loop {
            let left = end.saturating_duration_since(std::time::Instant::now());
            match self.recv(left) {
                Some(Err(())) => return true,
                Some(Ok(_)) => continue,
                None => {
                    // A write fails once the server has closed its end.
                    return overlapped_write_all(&self.file, &[0, 0, 0, 0]).is_err();
                }
            }
        }
    }
}

impl Drop for RawPipe {
    fn drop(&mut self) {
        // Unblock the reader thread's pending read so it exits and releases the handle.
        use std::os::windows::io::AsRawHandle;
        unsafe {
            let _ = windows::Win32::System::IO::CancelIoEx(
                windows::Win32::Foundation::HANDLE(self.file.as_raw_handle()),
                None,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Processes
// ---------------------------------------------------------------------------

/// A process started with a Low-integrity token.
pub struct LowProc {
    process: windows::Win32::Foundation::HANDLE,
}

impl LowProc {
    /// Waits up to `timeout` and returns the exit code (`None` on timeout; the process is then killed).
    pub fn wait(self, timeout: Duration) -> Option<u32> {
        use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
        use windows::Win32::System::Threading::{GetExitCodeProcess, TerminateProcess, WaitForSingleObject};
        unsafe {
            let waited = WaitForSingleObject(self.process, timeout.as_millis() as u32);
            let code = if waited == WAIT_OBJECT_0 {
                let mut c = 0u32;
                GetExitCodeProcess(self.process, &mut c).expect("GetExitCodeProcess");
                Some(c)
            } else {
                let _ = TerminateProcess(self.process, 99);
                None
            };
            let _ = CloseHandle(self.process);
            code
        }
    }
}

/// Starts `exe args…` with a Low-integrity copy of this process's token.
pub fn spawn_low_integrity(exe: &Path, args: &[&str]) -> LowProc {
    use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
    use windows::Win32::Security::Authorization::ConvertStringSidToSidW;
    use windows::Win32::Security::{
        DuplicateTokenEx, PSID, SID_AND_ATTRIBUTES, SecurityImpersonation, SetTokenInformation, TOKEN_ACCESS_MASK,
        TOKEN_ADJUST_DEFAULT, TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE, TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
        TokenIntegrityLevel, TokenPrimary,
    };
    use windows::Win32::System::SystemServices::SE_GROUP_INTEGRITY;
    use windows::Win32::System::Threading::{
        CREATE_NO_WINDOW, CreateProcessAsUserW, GetCurrentProcess, OpenProcessToken, PROCESS_INFORMATION, STARTUPINFOW,
    };
    use windows::core::{HSTRING, PWSTR};

    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_DUPLICATE | TOKEN_ADJUST_DEFAULT | TOKEN_QUERY | TOKEN_ASSIGN_PRIMARY,
            &mut token,
        )
        .expect("OpenProcessToken");
        let mut low = HANDLE::default();
        DuplicateTokenEx(
            token,
            TOKEN_ACCESS_MASK(0),
            None,
            SecurityImpersonation,
            TokenPrimary,
            &mut low,
        )
        .expect("DuplicateTokenEx");
        let mut sid = PSID::default();
        ConvertStringSidToSidW(&HSTRING::from("S-1-16-4096"), &mut sid).expect("ConvertStringSidToSidW");
        let sid_len = windows::Win32::Security::GetLengthSid(sid) as usize;
        let header_len = std::mem::size_of::<TOKEN_MANDATORY_LABEL>();
        let mut label_buf = vec![0u8; header_len + sid_len];
        std::ptr::copy_nonoverlapping(sid.0 as *const u8, label_buf.as_mut_ptr().add(header_len), sid_len);
        let label = TOKEN_MANDATORY_LABEL {
            Label: SID_AND_ATTRIBUTES {
                Sid: PSID(label_buf.as_mut_ptr().add(header_len) as *mut core::ffi::c_void),
                Attributes: SE_GROUP_INTEGRITY as u32,
            },
        };
        std::ptr::write_unaligned(label_buf.as_mut_ptr() as *mut TOKEN_MANDATORY_LABEL, label);
        SetTokenInformation(
            low,
            TokenIntegrityLevel,
            label_buf.as_ptr() as *const core::ffi::c_void,
            label_buf.len() as u32,
        )
        .expect("SetTokenInformation(TokenIntegrityLevel)");

        let quote_arg = |s: &str| {
            let escaped = s.replace('"', "\\\"");
            format!("\"{escaped}\"")
        };
        let mut cmd = quote_arg(&exe.display().to_string());
        for a in args {
            cmd.push(' ');
            cmd.push_str(&quote_arg(a));
        }
        let mut wide: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
        let si = STARTUPINFOW {
            cb: std::mem::size_of::<STARTUPINFOW>() as u32,
            ..Default::default()
        };
        let mut pi = PROCESS_INFORMATION::default();
        CreateProcessAsUserW(
            Some(low),
            None,
            Some(PWSTR(wide.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_NO_WINDOW,
            None,
            None,
            &si,
            &mut pi,
        )
        .expect("CreateProcessAsUserW");
        let _ = CloseHandle(pi.hThread);
        let _ = CloseHandle(low);
        let _ = CloseHandle(token);
        let _ = LocalFree(Some(HLOCAL(sid.0)));
        LowProc { process: pi.hProcess }
    }
}

/// True once a server instance of the named pipe exists (polls up to `timeout`).
pub fn wait_pipe_exists(pipe_name: &str, timeout: Duration) -> bool {
    use windows::Win32::System::Pipes::WaitNamedPipeW;
    use windows::core::HSTRING;
    let path = HSTRING::from(pipe_path(pipe_name));
    wait_until(timeout, || unsafe { WaitNamedPipeW(&path, 1).as_bool() })
}

/// Creates (squats) a first instance of the named pipe in this process. Keep the handle alive.
pub fn squat_pipe(pipe_name: &str) -> windows::Win32::Foundation::HANDLE {
    use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
    use windows::Win32::System::Pipes::{CreateNamedPipeW, PIPE_READMODE_MESSAGE, PIPE_TYPE_MESSAGE, PIPE_WAIT};
    use windows::core::HSTRING;
    unsafe {
        let h = CreateNamedPipeW(
            &HSTRING::from(pipe_path(pipe_name)),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT,
            4,
            65536,
            65536,
            0,
            None,
        );
        assert!(!h.is_invalid(), "squat_pipe: CreateNamedPipeW failed");
        h
    }
}

/// Reads `size` bytes of a named file-mapping section, opened read-only.
pub fn read_mapping(name: &str, size: usize) -> Vec<u8> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Memory::{FILE_MAP_READ, MapViewOfFile, OpenFileMappingW, UnmapViewOfFile};
    use windows::core::HSTRING;
    unsafe {
        let h = OpenFileMappingW(FILE_MAP_READ.0, false, &HSTRING::from(name))
            .expect("C-47: open the user-layer section read-only");
        let view = MapViewOfFile(h, FILE_MAP_READ, 0, 0, size);
        assert!(!view.Value.is_null(), "C-47: map the user-layer section");
        let bytes = std::slice::from_raw_parts(view.Value as *const u8, size).to_vec();
        let _ = UnmapViewOfFile(view);
        let _ = CloseHandle(h);
        bytes
    }
}

/// True when this process can open the section for writing.
pub fn mapping_writable(name: &str) -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Memory::{FILE_MAP_WRITE, MapViewOfFile, OpenFileMappingW, UnmapViewOfFile};
    use windows::core::HSTRING;
    unsafe {
        match OpenFileMappingW(FILE_MAP_WRITE.0, false, &HSTRING::from(name)) {
            Err(_) => false,
            Ok(h) => {
                let view = MapViewOfFile(h, FILE_MAP_WRITE, 0, 0, 0);
                let ok = !view.Value.is_null();
                if ok {
                    let _ = UnmapViewOfFile(view);
                }
                let _ = CloseHandle(h);
                ok
            }
        }
    }
}

/// True when this process runs elevated.
pub fn is_elevated() -> bool {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut el = TOKEN_ELEVATION::default();
        let mut len = 0u32;
        GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut el as *mut _ as *mut core::ffi::c_void),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        )
        .is_ok()
            && el.TokenIsElevated != 0
    }
}

/// True when `HKLM\<subkey>` exists (64-bit view).
pub fn hklm_key_exists(subkey: &str) -> bool {
    use windows::Win32::System::Registry::{
        HKEY, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY, RegCloseKey, RegOpenKeyExW,
    };
    use windows::core::HSTRING;
    unsafe {
        let mut k = HKEY::default();
        let ok = RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            &HSTRING::from(subkey),
            Some(0),
            KEY_READ | KEY_WOW64_64KEY,
            &mut k,
        )
        .is_ok();
        if ok {
            let _ = RegCloseKey(k);
        }
        ok
    }
}

/// Reads a REG_SZ value from `HKLM\<subkey>` (64-bit view); `name` "" is the default value.
pub fn hklm_string(subkey: &str, name: &str) -> Option<String> {
    use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6464KEY, RegGetValueW};
    use windows::core::HSTRING;
    unsafe {
        let mut buf = vec![0u16; 2048];
        let mut len = (buf.len() * 2) as u32;
        let r = RegGetValueW(
            HKEY_LOCAL_MACHINE,
            &HSTRING::from(subkey),
            &HSTRING::from(name),
            RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY,
            None,
            Some(buf.as_mut_ptr() as *mut core::ffi::c_void),
            Some(&mut len),
        );
        if r.is_err() {
            return None;
        }
        let n = (len as usize / 2).saturating_sub(1);
        Some(String::from_utf16_lossy(&buf[..n]))
    }
}

/// `{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}` upper-case registry form of a GUID.
pub fn guid_braced(g: &windows_core::GUID) -> String {
    format!("{{{:?}}}", g).to_ascii_uppercase()
}

// ---------------------------------------------------------------------------
// PE import tables (INV-11)
// ---------------------------------------------------------------------------

/// Lower-case names of every DLL a PE file imports, including delay-loaded imports.
pub fn pe_imports(path: &Path) -> Vec<String> {
    let b = std::fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let u16_at = |o: usize| u16::from_le_bytes([b[o], b[o + 1]]) as usize;
    let u32_at = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) as usize;
    assert_eq!(&b[0..2], b"MZ", "{} is not a PE file", path.display());
    let pe = u32_at(0x3C);
    assert_eq!(&b[pe..pe + 4], b"PE\0\0");
    let coff = pe + 4;
    let nsec = u16_at(coff + 2);
    let opt_size = u16_at(coff + 16);
    let opt = coff + 20;
    let magic = u16_at(opt);
    let dd = opt + if magic == 0x20B { 112 } else { 96 };
    let sections: Vec<(usize, usize, usize)> = (0..nsec)
        .map(|i| {
            let s = opt + opt_size + i * 40;
            (u32_at(s + 12), u32_at(s + 8).max(u32_at(s + 16)), u32_at(s + 20))
        })
        .collect();
    let rva = |r: usize| -> Option<usize> {
        sections
            .iter()
            .find(|(va, sz, _)| r >= *va && r < va + sz)
            .map(|(va, _, raw)| r - va + raw)
    };
    let cstr = |o: usize| -> String {
        let end = b[o..].iter().position(|&c| c == 0).map(|n| o + n).unwrap_or(b.len());
        String::from_utf8_lossy(&b[o..end]).to_ascii_lowercase()
    };
    let mut out = Vec::new();
    let imp = u32_at(dd + 8);
    if imp != 0
        && let Some(mut o) = rva(imp)
    {
        while o + 20 <= b.len() && b[o..o + 20].iter().any(|&x| x != 0) {
            if let Some(n) = rva(u32_at(o + 12)) {
                out.push(cstr(n));
            }
            o += 20;
        }
    }
    let dly = u32_at(dd + 13 * 8);
    if dly != 0
        && let Some(mut o) = rva(dly)
    {
        while o + 32 <= b.len() && b[o..o + 32].iter().any(|&x| x != 0) {
            if let Some(n) = rva(u32_at(o + 4)) {
                out.push(cstr(n));
            }
            o += 32;
        }
    }
    out
}

/// PE optional-header Subsystem (2 = Windows GUI, 3 = console).
pub fn pe_subsystem(path: &Path) -> u16 {
    let b = std::fs::read(path).expect("read PE");
    let pe = u32::from_le_bytes([b[0x3C], b[0x3D], b[0x3E], b[0x3F]]) as usize;
    let opt = pe + 24;
    u16::from_le_bytes([b[opt + 68], b[opt + 69]])
}

/// Visible top-level windows owned by process `pid`.
pub fn visible_windows_of(pid: u32) -> usize {
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible};
    use windows::core::BOOL;
    struct Ctx {
        pid: u32,
        n: usize,
    }
    unsafe extern "system" fn cb(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            let ctx = &mut *(l.0 as *mut Ctx);
            let mut p = 0u32;
            GetWindowThreadProcessId(h, Some(&mut p));
            if p == ctx.pid && IsWindowVisible(h).as_bool() {
                ctx.n += 1;
            }
            BOOL(1)
        }
    }
    let mut ctx = Ctx { pid, n: 0 };
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut ctx as *mut Ctx as isize));
    }
    ctx.n
}

/// Session id of this process.
pub fn session_id() -> u32 {
    use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    let mut s = 0u32;
    unsafe { ProcessIdToSessionId(std::process::id(), &mut s).expect("ProcessIdToSessionId") };
    s
}

/// String SID of the current user.
pub fn user_sid() -> String {
    use windows::Win32::Foundation::{HANDLE, HLOCAL, LocalFree};
    use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows::core::PWSTR;
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).expect("OpenProcessToken");
        let mut buf = vec![0u8; 512];
        let mut len = 0u32;
        GetTokenInformation(
            token,
            TokenUser,
            Some(buf.as_mut_ptr() as *mut core::ffi::c_void),
            buf.len() as u32,
            &mut len,
        )
        .expect("GetTokenInformation(TokenUser)");
        let tu = &*(buf.as_ptr() as *const TOKEN_USER);
        let mut s = PWSTR::null();
        ConvertSidToStringSidW(tu.User.Sid, &mut s).expect("ConvertSidToStringSidW");
        let out = s.to_string().unwrap_or_default();
        let _ = LocalFree(Some(HLOCAL(s.0 as *mut core::ffi::c_void)));
        let _ = windows::Win32::Foundation::CloseHandle(token);
        out
    }
}

// ---------------------------------------------------------------------------
// Windows Installer database (read-only)
// ---------------------------------------------------------------------------

/// Runs a read-only SQL query on an MSI file and returns the first `columns` string fields of
/// every row. Used by the C-85 check of the built MSI's `MsiLockPermissionsEx` table.
pub fn msi_query(msi: &Path, sql: &str, columns: u32) -> Result<Vec<Vec<String>>, String> {
    use windows::Win32::System::ApplicationInstallationAndServicing::{
        MSIDBOPEN_READONLY, MSIHANDLE, MsiCloseHandle, MsiDatabaseOpenViewW, MsiOpenDatabaseW, MsiRecordGetStringW,
        MsiViewExecute, MsiViewFetch,
    };
    use windows::core::{HSTRING, PWSTR};

    const ERROR_SUCCESS: u32 = 0;
    const ERROR_NO_MORE_ITEMS: u32 = 259;
    const ERROR_MORE_DATA: u32 = 234;

    struct H(MSIHANDLE);
    impl Drop for H {
        fn drop(&mut self) {
            unsafe {
                MsiCloseHandle(self.0);
            }
        }
    }

    let mut db = MSIHANDLE::default();
    let rc = unsafe { MsiOpenDatabaseW(&HSTRING::from(msi.as_os_str()), MSIDBOPEN_READONLY, &mut db) };
    if rc != ERROR_SUCCESS {
        return Err(format!("MsiOpenDatabaseW({}) failed: {rc}", msi.display()));
    }
    let db = H(db);
    let mut view = MSIHANDLE::default();
    let rc = unsafe { MsiDatabaseOpenViewW(db.0, &HSTRING::from(sql), &mut view) };
    if rc != ERROR_SUCCESS {
        return Err(format!(
            "MsiDatabaseOpenViewW({sql}) failed: {rc} (does the table exist?)"
        ));
    }
    let view = H(view);
    let rc = unsafe { MsiViewExecute(view.0, MSIHANDLE::default()) };
    if rc != ERROR_SUCCESS {
        return Err(format!("MsiViewExecute failed: {rc}"));
    }
    let mut rows = Vec::new();
    loop {
        let mut rec = MSIHANDLE::default();
        let rc = unsafe { MsiViewFetch(view.0, &mut rec) };
        if rc == ERROR_NO_MORE_ITEMS {
            break;
        }
        if rc != ERROR_SUCCESS {
            return Err(format!("MsiViewFetch failed: {rc}"));
        }
        let rec = H(rec);
        let mut row = Vec::new();
        for field in 1..=columns {
            let mut empty = [0u16; 1];
            let mut len = 0u32;
            let rc = unsafe { MsiRecordGetStringW(rec.0, field, Some(PWSTR(empty.as_mut_ptr())), Some(&mut len)) };
            if rc != ERROR_SUCCESS && rc != ERROR_MORE_DATA {
                return Err(format!("MsiRecordGetStringW(field {field}) failed: {rc}"));
            }
            let mut buf = vec![0u16; len as usize + 1];
            let mut cap = buf.len() as u32;
            let rc = unsafe { MsiRecordGetStringW(rec.0, field, Some(PWSTR(buf.as_mut_ptr())), Some(&mut cap)) };
            if rc != ERROR_SUCCESS {
                return Err(format!("MsiRecordGetStringW(field {field}) failed: {rc}"));
            }
            row.push(String::from_utf16_lossy(&buf[..cap as usize]));
        }
        rows.push(row);
    }
    Ok(rows)
}
