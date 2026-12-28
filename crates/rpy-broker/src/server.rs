//! The named-pipe server (C-46 to C-53): one first-instance pipe per broker (C-51), an overlapped accept
//! loop, bounded per-connection threads, the identity check (C-48), the Hello handshake (C-48), and the
//! config watcher (C-38, C-39).

use std::ffi::c_void;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::sync_channel;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_IO_PENDING, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED,
    GetLastError, HANDLE, HLOCAL, LocalFree, WAIT_OBJECT_0,
};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1, SE_FILE_OBJECT,
    SetNamedSecurityInfoW,
};
use windows::Win32::Security::{
    ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, PSECURITY_DESCRIPTOR,
    SECURITY_ATTRIBUTES,
};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, PIPE_ACCESS_DUPLEX, ReadFile, WriteFile,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use windows::Win32::System::Threading::{
    CreateEventW, ResetEvent, SetEvent, WaitForMultipleObjects,
};
use windows::core::{BOOL, HRESULT, HSTRING, PWSTR};

use rpy_core::ipc::{
    ClientKind, MAX_BODY_BYTES, PROTOCOL_VERSION, Request, Response, decode_frame, encode_frame,
    pipe_path,
};

use crate::rules::LearnRateLimiter;
use crate::service::{ClientCtx, Service};
use crate::{BrokerError, BrokerOptions};

/// How long a new connection may take to send its Hello.
const HELLO_WAIT: Duration = Duration::from_secs(30);

/// Maximum time allowed to finish reading a frame body or writing a response frame.
const IO_TIMEOUT: Duration = Duration::from_secs(5);

/// Maximum concurrent client connections accepted by one broker.
const MAX_CONNECTIONS: usize = 64;

/// Maximum queued push notifications per subscribed TIP connection.
const NOTIFY_QUEUE_CAP: usize = 64;

/// `FILE_GENERIC_READ | FILE_GENERIC_WRITE | FILE_CREATE_PIPE_INSTANCE` (0x0012_019F).
/// Same-user Medium-IL broker needs `FILE_CREATE_PIPE_INSTANCE` (0x0004) to create subsequent instances;
/// `S:(ML;;NW;;;ME)` blocks Low-IL and AppContainer processes, and other users are excluded by the DACL.
const PIPE_CLIENT_ACCESS: u32 = 0x0012_019F;

/// Owned manual-reset Win32 event handle that is safe to share across threads.
struct EventHandle(usize);

impl EventHandle {
    fn new_manual_reset() -> Result<Self, BrokerError> {
        // SAFETY: creates an anonymous manual-reset, initially unsignaled event.
        let h = unsafe { CreateEventW(None, true, false, None) }
            .map_err(|e| BrokerError::new("E-06", format!("CreateEventW failed: {e}")))?;
        Ok(EventHandle(h.0 as usize))
    }

    fn raw(&self) -> HANDLE {
        HANDLE(self.0 as *mut c_void)
    }

    fn signal(&self) {
        // SAFETY: `self.0` is a valid event handle owned by this wrapper.
        unsafe {
            let _ = SetEvent(self.raw());
        }
    }
}

impl Drop for EventHandle {
    fn drop(&mut self) {
        // SAFETY: `self.0` was created by `CreateEventW` and is closed once on drop.
        unsafe {
            let _ = CloseHandle(self.raw());
        }
    }
}

/// Self-relative security descriptor from SDDL, freed on drop.
struct Descriptor(PSECURITY_DESCRIPTOR);

impl Descriptor {
    fn from_sddl(sddl: &str) -> Result<Self, u32> {
        let sddl = HSTRING::from(sddl);
        let mut psd = PSECURITY_DESCRIPTOR::default();
        // SAFETY: `sddl` is a valid wide string; `psd` receives a LocalAlloc descriptor freed on drop.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &sddl,
                SDDL_REVISION_1,
                &mut psd,
                None,
            )
        }
        .map_err(|_| unsafe { GetLastError().0 })?;
        Ok(Descriptor(psd))
    }
}

impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: `self.0` was allocated by `ConvertStringSecurityDescriptorToSecurityDescriptorW`.
        unsafe {
            let _ = LocalFree(Some(HLOCAL(self.0.0)));
        }
    }
}

/// A running broker. Dropping it does not stop it; call `shutdown`.
pub struct Running {
    stop: Arc<AtomicBool>,
    stop_event: Arc<EventHandle>,
    service: Arc<Service>,
    accept: Option<JoinHandle<()>>,
    watcher: Option<JoinHandle<()>>,
}

impl Running {
    pub fn wait(&self) {
        while !self.stop.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(100));
        }
        self.stop_event.signal();
    }

    pub fn shutdown(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.stop_event.signal();
        if let Some(h) = self.accept.take() {
            let _ = h.join();
        }
        if let Some(h) = self.watcher.take() {
            let _ = h.join();
        }
        self.service.close_layers();
        self.service.log_event("stopped", "");
    }
}

/// Applies B.6 AppContainer read/execute ACLs (`S-1-15-2-1`, `S-1-15-2-2`) to `shared_dir` (C-52, F-07).
fn apply_shared_dir_acl(
    shared_dir: &Path,
    owner_sid: &str,
    is_app_container: bool,
) -> Result<(), BrokerError> {
    let sddl = format!(
        "D:AI(A;OICI;FA;;;{owner_sid})(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;GRGX;;;S-1-15-2-1)(A;OICI;GRGX;;;S-1-15-2-2)"
    );
    let desc = match Descriptor::from_sddl(&sddl) {
        Ok(d) => d,
        Err(_) if is_app_container => return Ok(()),
        Err(e) => {
            return Err(BrokerError::new(
                "E-06",
                format!("cannot build shared dir ACL (win32={e})"),
            ));
        }
    };
    let mut present = BOOL(0);
    let mut defaulted = BOOL(0);
    let mut dacl: *mut ACL = std::ptr::null_mut();
    // SAFETY: `desc.0` is a valid security descriptor for the duration of the call.
    if unsafe { GetSecurityDescriptorDacl(desc.0, &mut present, &mut dacl, &mut defaulted) }
        .is_err()
        || !present.as_bool()
        || dacl.is_null()
    {
        return if is_app_container {
            Ok(())
        } else {
            Err(BrokerError::new("E-06", "cannot extract shared dir DACL"))
        };
    }
    let mut wide: Vec<u16> = shared_dir
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: `wide` is a NUL-terminated wide path and `dacl` points inside `desc.0` which lives for the call.
    let err = unsafe {
        SetNamedSecurityInfoW(
            PWSTR(wide.as_mut_ptr()),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            None,
            None,
            Some(dacl),
            None,
        )
    };
    if err.0 != 0 && !is_app_container {
        return Err(BrokerError::new(
            "E-06",
            format!("cannot apply shared dir ACL (win32={})", err.0),
        ));
    }
    Ok(())
}

/// Creates one overlapped pipe instance with an explicit DACL omitting `FILE_CREATE_PIPE_INSTANCE`.
/// The first instance of a name fails when another process already serves it (C-51, E-21).
fn create_instance(
    name: &str,
    first: bool,
    owner_sid: &str,
    medium_or_higher: bool,
) -> Result<HANDLE, u32> {
    let path = HSTRING::from(pipe_path(name));
    let sddl = if medium_or_higher {
        format!(
            "D:(A;;0x{PIPE_CLIENT_ACCESS:08X};;;{owner_sid})(A;;GA;;;SY)(A;;GA;;;BA)S:(ML;;NRNW;;;ME)"
        )
    } else {
        format!("D:(A;;0x{PIPE_CLIENT_ACCESS:08X};;;{owner_sid})(A;;GA;;;SY)(A;;GA;;;BA)")
    };
    let desc = Descriptor::from_sddl(&sddl)?;
    let attrs = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: desc.0.0,
        bInheritHandle: BOOL(0),
    };
    let mut mode = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED;
    if first {
        mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
    }
    // SAFETY: `path` and `attrs` (with `desc`) live for the duration of the call.
    let h = unsafe {
        CreateNamedPipeW(
            &path,
            mode,
            // PIPE_REJECT_REMOTE_CLIENTS: a client over the network would give a pid from another machine, which
            // the identity check (C-48) cannot judge. TB-2 is a local, same-user client only.
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            64 * 1024,
            64 * 1024,
            0,
            Some(&attrs as *const SECURITY_ATTRIBUTES),
        )
    };
    if h.is_invalid() {
        // SAFETY: reads the last Win32 error set by CreateNamedPipeW on this thread.
        Err(unsafe { GetLastError().0 })
    } else {
        Ok(h)
    }
}

/// Creates the first instance and starts the accept loop and the config watcher.
pub fn start(opts: BrokerOptions) -> Result<Running, BrokerError> {
    let own = rpy_core::win::own_identity()
        .map_err(|_| BrokerError::new("E-06", "cannot read broker process identity"))?;
    let owner_sid = own.user_sid.clone();
    let medium_or_higher = own.integrity_rid >= rpy_core::win::INTEGRITY_MEDIUM;
    let is_app_container = own.app_container;

    let first =
        create_instance(&opts.pipe_name, true, &owner_sid, medium_or_higher).map_err(|e| {
            if e == ERROR_ACCESS_DENIED.0 || e == ERROR_PIPE_BUSY.0 {
                BrokerError::new(
                    "E-21",
                    "a broker already serves this pipe name, or the name is taken",
                )
            } else {
                BrokerError::new("E-06", format!("cannot create broker pipe (win32={e})"))
            }
        })?;
    let prepare = || -> Result<(), BrokerError> {
        std::fs::create_dir_all(opts.data_dir.join("logs"))
            .and_then(|_| std::fs::create_dir_all(&opts.shared_dir))
            .map_err(|e| {
                BrokerError::new("E-06", format!("cannot create the broker directories: {e}"))
            })?;
        apply_shared_dir_acl(&opts.shared_dir, &owner_sid, is_app_container)?;
        crate::service::ensure_default_config(&opts.shared_dir)
            .map_err(|code| BrokerError::new(code, "cannot write the default config"))
    };
    if let Err(e) = prepare() {
        close(first);
        return Err(e);
    }
    let stop = Arc::new(AtomicBool::new(false));
    let stop_event = match EventHandle::new_manual_reset() {
        Ok(ev) => Arc::new(ev),
        Err(e) => {
            close(first);
            return Err(e);
        }
    };
    let service = match Service::open(&opts.data_dir, &opts.shared_dir, stop.clone()) {
        Ok(s) => Arc::new(s),
        Err(code) => {
            close(first);
            return Err(BrokerError::new(
                code,
                "the broker store could not be opened",
            ));
        }
    };
    service.log_event("started", "");

    let raw = first.0 as usize;
    let active_conns = Arc::new(AtomicUsize::new(0));
    let accept = {
        let service = service.clone();
        let name = opts.pipe_name.clone();
        let stop_event = stop_event.clone();
        std::thread::spawn(move || {
            accept_loop(
                service,
                name,
                owner_sid,
                medium_or_higher,
                HANDLE(raw as *mut c_void),
                stop_event,
                active_conns,
            );
        })
    };
    let watcher = {
        let service = service.clone();
        let stop_event = stop_event.clone();
        std::thread::spawn(move || watch_config(service, stop_event))
    };
    Ok(Running {
        stop,
        stop_event,
        service,
        accept: Some(accept),
        watcher: Some(watcher),
    })
}

fn close(h: HANDLE) {
    // SAFETY: `h` is a pipe handle this module created and owns; it is closed exactly once.
    unsafe {
        let _ = CloseHandle(h);
    }
}

/// Serves each connection on its own bounded thread (C-46).
fn accept_loop(
    service: Arc<Service>,
    name: String,
    owner_sid: String,
    medium_or_higher: bool,
    first: HANDLE,
    stop_event: Arc<EventHandle>,
    active_conns: Arc<AtomicUsize>,
) {
    let Ok(connect_event) = EventHandle::new_manual_reset() else {
        close(first);
        return;
    };
    let mut current = first;
    loop {
        if service.stop.load(Ordering::SeqCst) {
            close(current);
            break;
        }
        // SAFETY: reset manual-reset event before starting a new overlapped ConnectNamedPipe.
        unsafe {
            let _ = ResetEvent(connect_event.raw());
        }
        let mut ov = OVERLAPPED {
            hEvent: connect_event.raw(),
            ..Default::default()
        };
        // SAFETY: `current` is an overlapped pipe instance; `ov` stays alive until completion or cancel.
        let connected = match unsafe { ConnectNamedPipe(current, Some(&mut ov)) } {
            Ok(()) => true,
            Err(e) if e.code() == HRESULT::from(ERROR_PIPE_CONNECTED) => true,
            Err(e) if e.code() == HRESULT::from(ERROR_IO_PENDING) => {
                let handles = [connect_event.raw(), stop_event.raw()];
                // SAFETY: both handles are valid manual-reset events.
                let wait = unsafe { WaitForMultipleObjects(&handles, false, u32::MAX) };
                if wait == WAIT_OBJECT_0 {
                    let mut ignored = 0u32;
                    // SAFETY: `connect_event` was signaled so `ConnectNamedPipe` completed.
                    unsafe { GetOverlappedResult(current, &ov, &mut ignored, false) }.is_ok()
                } else {
                    // Shutdown signaled: cancel pending ConnectNamedPipe before returning.
                    // SAFETY: `current` and `ov` are valid until `GetOverlappedResult` completes.
                    unsafe {
                        let _ = CancelIoEx(current, Some(&ov as *const _));
                        let mut ignored = 0u32;
                        let _ = GetOverlappedResult(current, &ov, &mut ignored, true);
                    }
                    close(current);
                    break;
                }
            }
            Err(_) => false,
        };
        if service.stop.load(Ordering::SeqCst) {
            close(current);
            break;
        }
        // Pre-create the next pipe instance BEFORE handing off or closing `current`, so the pipe object never
        // drops to zero instances (eliminating transient ERROR_FILE_NOT_FOUND and pipe-squatting windows).
        let next = create_instance(&name, false, &owner_sid, medium_or_higher);
        if connected {
            let prev = active_conns.fetch_add(1, Ordering::AcqRel);
            if prev < MAX_CONNECTIONS {
                let svc = service.clone();
                let stop_ev = stop_event.clone();
                let conns = active_conns.clone();
                let raw = current.0 as usize;
                std::thread::spawn(move || {
                    serve(svc, HANDLE(raw as *mut c_void), stop_ev, conns);
                });
            } else {
                active_conns.fetch_sub(1, Ordering::AcqRel);
                // SAFETY: `current` is an open connected pipe handle we are rejecting due to connection cap.
                unsafe {
                    let _ = DisconnectNamedPipe(current);
                }
                close(current);
            }
        } else {
            close(current);
        }
        current = match next {
            Ok(h) => h,
            Err(_) => break,
        };
    }
}

/// Polls the config file so a change is seen within 1 s (C-39), and also forwards `service.stop` to `stop_event`.
fn watch_config(service: Arc<Service>, stop_event: Arc<EventHandle>) {
    let mut since_reload = Duration::ZERO;
    while !service.stop.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(100));
        since_reload += Duration::from_millis(100);
        if since_reload >= Duration::from_millis(500) {
            service.reload_config();
            since_reload = Duration::ZERO;
        }
    }
    stop_event.signal();
}

enum ReadStatus {
    Ok,
    Timeout,
    Stopped,
    Failed,
}

fn wait_io(
    handle: HANDLE,
    ov: &mut OVERLAPPED,
    io_event: HANDLE,
    stop_event: HANDLE,
    timeout: Duration,
) -> Result<u32, ReadStatus> {
    let handles = [io_event, stop_event];
    let ms = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
    // SAFETY: both handles are valid event handles.
    let wait = unsafe { WaitForMultipleObjects(&handles, false, ms) };
    if wait == WAIT_OBJECT_0 {
        let mut transferred = 0u32;
        // SAFETY: `io_event` signaled, so the overlapped operation completed.
        unsafe { GetOverlappedResult(handle, ov, &mut transferred, false) }
            .map_err(|_| ReadStatus::Failed)?;
        Ok(transferred)
    } else {
        // Cancel pending I/O and wait for cancellation so `ov` and buffer are never dangling on return.
        // If the I/O actually completed before CancelIoEx took effect, preserve those bytes so the
        // byte-mode pipe stream never desynchronizes (SEC-07).
        let mut transferred = 0u32;
        // SAFETY: `handle` and `ov` are valid until `GetOverlappedResult` completes.
        let res = unsafe {
            let _ = CancelIoEx(handle, Some(ov as *const _));
            GetOverlappedResult(handle, ov, &mut transferred, true)
        };
        if res.is_ok() && transferred > 0 {
            return Ok(transferred);
        }
        if wait.0 == WAIT_OBJECT_0.0 + 1 {
            Err(ReadStatus::Stopped)
        } else {
            Err(ReadStatus::Timeout)
        }
    }
}

fn read_exact_deadline(
    handle: HANDLE,
    io_event: HANDLE,
    stop_event: HANDLE,
    buf: &mut [u8],
    filled: &mut usize,
    deadline: Instant,
) -> ReadStatus {
    while *filled < buf.len() {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return ReadStatus::Timeout;
        }
        // SAFETY: reset manual-reset event before starting a new overlapped I/O call.
        unsafe {
            let _ = ResetEvent(io_event);
        }
        let mut ov = OVERLAPPED {
            hEvent: io_event,
            ..Default::default()
        };
        // SAFETY: `handle` is an overlapped pipe handle; pass `None` for byte-count and query
        // `GetOverlappedResult` on synchronous completion (SEC-11).
        let res = unsafe { ReadFile(handle, Some(&mut buf[*filled..]), None, Some(&mut ov)) };
        let n = match res {
            Ok(()) => {
                let mut transferred = 0u32;
                // SAFETY: `ReadFile` completed synchronously on `ov`.
                match unsafe { GetOverlappedResult(handle, &ov, &mut transferred, false) } {
                    Ok(()) => transferred as usize,
                    Err(_) => return ReadStatus::Failed,
                }
            }
            Err(e) if e.code() == HRESULT::from(ERROR_IO_PENDING) => {
                match wait_io(handle, &mut ov, io_event, stop_event, left) {
                    Ok(n) => n as usize,
                    Err(status) => return status,
                }
            }
            Err(_) => return ReadStatus::Failed,
        };
        if n == 0 {
            return ReadStatus::Failed;
        }
        *filled += n;
    }
    ReadStatus::Ok
}

fn write_all_deadline(
    handle: HANDLE,
    io_event: HANDLE,
    stop_event: HANDLE,
    mut buf: &[u8],
    deadline: Instant,
) -> bool {
    while !buf.is_empty() {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return false;
        }
        // SAFETY: reset manual-reset event before starting a new overlapped I/O call.
        unsafe {
            let _ = ResetEvent(io_event);
        }
        let mut ov = OVERLAPPED {
            hEvent: io_event,
            ..Default::default()
        };
        // SAFETY: `handle` is an overlapped pipe handle; pass `None` for byte-count and query
        // `GetOverlappedResult` on synchronous completion (SEC-11).
        let res = unsafe { WriteFile(handle, Some(buf), None, Some(&mut ov)) };
        let n = match res {
            Ok(()) => {
                let mut transferred = 0u32;
                // SAFETY: `WriteFile` completed synchronously on `ov`.
                match unsafe { GetOverlappedResult(handle, &ov, &mut transferred, false) } {
                    Ok(()) => transferred as usize,
                    Err(_) => return false,
                }
            }
            Err(e) if e.code() == HRESULT::from(ERROR_IO_PENDING) => {
                match wait_io(handle, &mut ov, io_event, stop_event, left) {
                    Ok(n) => n as usize,
                    Err(_) => return false,
                }
            }
            Err(_) => return false,
        };
        if n == 0 {
            return false;
        }
        buf = &buf[n..];
    }
    true
}

fn send(handle: HANDLE, io_event: HANDLE, stop_event: HANDLE, msg: &Response) -> bool {
    let Ok(frame) = encode_frame(msg) else {
        return false;
    };
    write_all_deadline(
        handle,
        io_event,
        stop_event,
        &frame,
        Instant::now() + IO_TIMEOUT,
    )
}

enum FrameRead {
    Frame(Vec<u8>),
    Timeout,
    Stopped,
    Closed,
    Invalid,
}

/// Persistent 4-byte length-header accumulator across `FrameRead::Timeout` polls (SEC-07).
#[derive(Default)]
struct HeaderBuf {
    bytes: [u8; 4],
    len: usize,
}

fn read_frame(
    handle: HANDLE,
    io_event: HANDLE,
    stop_event: HANDLE,
    hdr: &mut HeaderBuf,
    header_wait: Duration,
) -> FrameRead {
    match read_exact_deadline(
        handle,
        io_event,
        stop_event,
        &mut hdr.bytes,
        &mut hdr.len,
        Instant::now() + header_wait,
    ) {
        ReadStatus::Ok => {}
        ReadStatus::Timeout => return FrameRead::Timeout,
        ReadStatus::Stopped => return FrameRead::Stopped,
        ReadStatus::Failed => return FrameRead::Closed,
    }
    let len_bytes = hdr.bytes;
    hdr.len = 0;
    let len = u32::from_le_bytes(len_bytes) as usize;
    if len > MAX_BODY_BYTES {
        return FrameRead::Invalid;
    }
    let mut frame = Vec::with_capacity(4 + len);
    frame.extend_from_slice(&len_bytes);
    frame.resize(4 + len, 0);
    let mut body_filled = 0usize;
    match read_exact_deadline(
        handle,
        io_event,
        stop_event,
        &mut frame[4..],
        &mut body_filled,
        Instant::now() + IO_TIMEOUT,
    ) {
        ReadStatus::Ok => FrameRead::Frame(frame),
        ReadStatus::Timeout => FrameRead::Closed,
        ReadStatus::Stopped => FrameRead::Stopped,
        ReadStatus::Failed => FrameRead::Closed,
    }
}

struct ConnGuard(Arc<AtomicUsize>);

impl Drop for ConnGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// One connection: identity (C-48), Hello, then requests and pushed notifications until it ends.
fn serve(
    service: Arc<Service>,
    handle: HANDLE,
    stop_event: Arc<EventHandle>,
    active_conns: Arc<AtomicUsize>,
) {
    let _guard = ConnGuard(active_conns);
    if let Ok(io_event) = EventHandle::new_manual_reset() {
        run_connection(&service, handle, io_event.raw(), stop_event.raw());
        // Bounded drain (50 ms max): wait for the client to read any final error/Ok frame and close its end
        // instead of calling blocking `FlushFileBuffers` (F-11) or immediately discarding unread bytes via
        // `DisconnectNamedPipe`.
        let mut drain = [0u8; 1];
        let mut drained = 0usize;
        let _ = read_exact_deadline(
            handle,
            io_event.raw(),
            stop_event.raw(),
            &mut drain,
            &mut drained,
            Instant::now() + Duration::from_millis(50),
        );
    }
    // Never call FlushFileBuffers here: a client that stops reading would hang this worker thread forever (F-11).
    // SAFETY: `handle` is owned by this thread and disconnected/closed exactly once.
    unsafe {
        let _ = DisconnectNamedPipe(handle);
    }
    close(handle);
}

fn run_connection(service: &Arc<Service>, handle: HANDLE, io_event: HANDLE, stop_event: HANDLE) {
    let Ok(own) = rpy_core::win::own_identity() else {
        return;
    };
    // C-48: pre-read check rejects Low-IL/AppContainer clients before reading any bytes. If `OpenProcess`
    // returns ERROR_ACCESS_DENIED (Ok(None)), the client may be High-IL (elevated); verify via
    // `ImpersonateNamedPipeClient` + `OpenThreadToken` immediately after reading `Hello` (F-12).
    let pre_read = rpy_core::win::pipe_client_identity_pre_read(handle);
    match &pre_read {
        Ok(Some(peer)) if peer.trusted_peer_of(&own) => {}
        Ok(None) => {}
        _ => {
            service.log_event("client_refused", "code=E-18");
            let _ = send(
                handle,
                io_event,
                stop_event,
                &Response::Error {
                    code: "E-18".into(),
                },
            );
            return;
        }
    }

    let mut hdr = HeaderBuf::default();
    let hello_frame = match read_frame(handle, io_event, stop_event, &mut hdr, HELLO_WAIT) {
        FrameRead::Frame(f) => f,
        FrameRead::Invalid => {
            let _ = send(
                handle,
                io_event,
                stop_event,
                &Response::Error {
                    code: "E-17".into(),
                },
            );
            return;
        }
        FrameRead::Timeout | FrameRead::Stopped | FrameRead::Closed => return,
    };

    // Now that bytes have been read from the pipe, `ImpersonateNamedPipeClient` works (including for High-IL
    // elevated clients) and closes any PID-reuse TOCTOU window (F-12).
    let post_read_trusted = match rpy_core::win::pipe_client_identity_impersonated(handle) {
        Ok(peer) => peer.trusted_peer_of(&own),
        Err(_) => matches!(&pre_read, Ok(Some(peer)) if peer.trusted_peer_of(&own)),
    };
    if !post_read_trusted {
        service.log_event("client_refused", "code=E-18");
        let _ = send(
            handle,
            io_event,
            stop_event,
            &Response::Error {
                code: "E-18".into(),
            },
        );
        return;
    }

    let kind = match decode_frame::<Request>(&hello_frame) {
        Ok(Request::Hello { protocol, kind }) if protocol == PROTOCOL_VERSION => kind,
        _ => {
            let _ = send(
                handle,
                io_event,
                stop_event,
                &Response::Error {
                    code: "E-17".into(),
                },
            );
            return;
        }
    };
    // C-47 (fix 0004 R1): a Tip client subscribes in the same locked step that reads the Welcome generation, so no
    // publish can fall between them. Pushes queue in `rx` and are written only after Welcome (R2). The guard lives
    // to the end of this function, so every return ends the subscription, including a failed Welcome (R4).
    let (tx, rx) = sync_channel::<Response>(NOTIFY_QUEUE_CAP);
    let subscription = (kind == ClientKind::Tip).then(|| service.subscribe(tx));
    let generation = match &subscription {
        Some(sub) => sub.generation,
        None => service.generation(),
    };
    if !send(
        handle,
        io_event,
        stop_event,
        &Response::Welcome {
            protocol: PROTOCOL_VERSION,
            generation,
        },
    ) {
        return;
    }

    let mut ctx = ClientCtx {
        kind,
        limiter: LearnRateLimiter::new(),
    };
    loop {
        if service.stop.load(Ordering::SeqCst) {
            break;
        }
        let mut pushed_ok = true;
        while let Ok(msg) = rx.try_recv() {
            if !send(handle, io_event, stop_event, &msg) {
                pushed_ok = false;
                break;
            }
        }
        if !pushed_ok {
            break;
        }
        // Wait up to 50 ms for the next frame header (or stop_event), then loop to flush any push notifications.
        match read_frame(
            handle,
            io_event,
            stop_event,
            &mut hdr,
            Duration::from_millis(50),
        ) {
            FrameRead::Timeout => continue,
            FrameRead::Stopped | FrameRead::Closed => break,
            FrameRead::Invalid => {
                service.log_event("frame_invalid", "code=E-19");
                let _ = send(
                    handle,
                    io_event,
                    stop_event,
                    &Response::Error {
                        code: "E-19".into(),
                    },
                );
                break;
            }
            FrameRead::Frame(frame) => match decode_frame::<Request>(&frame) {
                Ok(req) => {
                    let reply = service.dispatch(&mut ctx, req);
                    if !send(handle, io_event, stop_event, &reply.response) || reply.close {
                        if service.stop.load(Ordering::SeqCst) {
                            // Signal stop_event immediately on Request::Shutdown.
                            // SAFETY: `stop_event` is a valid manual-reset event handle.
                            unsafe {
                                let _ = SetEvent(stop_event);
                            }
                        }
                        break;
                    }
                }
                Err(_) => {
                    service.log_event("frame_invalid", "code=E-19");
                    let _ = send(
                        handle,
                        io_event,
                        stop_event,
                        &Response::Error {
                            code: "E-19".into(),
                        },
                    );
                    break;
                }
            },
        }
    }
}
