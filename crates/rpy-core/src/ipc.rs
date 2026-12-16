//! IPC protocol between the TIP / `rpy-ctl` and the broker (design.md A.5, C-46–C-50).
//!
//! Frames are a 4-byte little-endian body length and a UTF-8 JSON body of at most 1 MiB, with an external
//! `"type"` tag (C-46). The transport is a byte-mode named pipe. `Client` checks the server's identity
//! before it sends anything (C-50).

use std::collections::VecDeque;
use std::fmt;
use std::fs::File;
use std::time::{Duration, Instant};

#[cfg(not(windows))]
use std::io::{Read, Write};

use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 1;

/// C-46: the largest frame body, in bytes.
pub const MAX_BODY_BYTES: usize = 1024 * 1024;

/// The closed set of IPC error kinds (design.md A.11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IpcErrorKind {
    /// E-16: connect or request timeout, or no pipe.
    BrokerUnavailable,
    /// E-17: different protocol version.
    ProtocolMismatch,
    /// E-19: bad frame or bad field value.
    FrameInvalid,
    /// E-20: the pipe server fails C-50.
    ServerIdentityInvalid,
}

/// Error type of the IPC layer. Closed taxonomy: E-16, E-17, E-19, E-20.
#[derive(Debug)]
pub struct IpcError {
    kind: IpcErrorKind,
    detail: String,
}

impl IpcError {
    pub fn new(kind: IpcErrorKind, detail: impl Into<String>) -> IpcError {
        IpcError {
            kind,
            detail: detail.into(),
        }
    }

    /// The kind of this error.
    pub fn kind(&self) -> IpcErrorKind {
        self.kind
    }

    /// The design.md A.11 ID of this error, for example `"E-19"`.
    pub fn code(&self) -> &'static str {
        match self.kind {
            IpcErrorKind::BrokerUnavailable => "E-16",
            IpcErrorKind::ProtocolMismatch => "E-17",
            IpcErrorKind::FrameInvalid => "E-19",
            IpcErrorKind::ServerIdentityInvalid => "E-20",
        }
    }
}

impl fmt::Display for IpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code(), self.detail)
    }
}

impl std::error::Error for IpcError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientKind {
    Tip,
    Ctl,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Request {
    Hello { protocol: u32, kind: ClientKind },
    Learn { record: LearnRecordWire },
    Forget { record: LearnRecordWire },
    SetScript { script: String },
    GetUserLayer,
    Export { path: String },
    Import { path: String },
    Clear,
    RestoreLatestBackup,
    Status,
    Shutdown,
    Diag { code: String, count: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Response {
    Welcome {
        protocol: u32,
        generation: u64,
    },
    UserLayer {
        generation: u64,
        mapping: String,
        size: u64,
    },
    UserLayerChanged {
        generation: u64,
    },
    Exported {
        entries: usize,
    },
    Imported {
        added: usize,
        merged: usize,
        skipped: usize,
        first_errors: Vec<(usize, String)>,
    },
    Cleared,
    Restored {
        backup_time: u64,
    },
    Status {
        entries: usize,
        generation: u64,
        learning: bool,
        script: String,
        last_error: Option<String>,
        last_backup: Option<u64>,
        recovered: Option<String>,
        config_error: Option<String>,
    },
    Ok,
    Error {
        code: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearnRecordWire {
    pub text: String,
    pub syllables: Vec<String>,
}

/// C-46: encodes a message as a frame: a 4-byte little-endian body length, then the UTF-8 JSON body.
pub fn encode_frame(msg: &impl Serialize) -> Result<Vec<u8>, IpcError> {
    let body = serde_json::to_vec(msg)
        .map_err(|e| IpcError::new(IpcErrorKind::FrameInvalid, format!("cannot encode: {e}")))?;
    if body.len() > MAX_BODY_BYTES {
        return Err(IpcError::new(
            IpcErrorKind::FrameInvalid,
            "frame body is larger than 1 MiB",
        ));
    }
    let len = u32::try_from(body.len())
        .map_err(|_| IpcError::new(IpcErrorKind::FrameInvalid, "frame body is too long"))?;
    let mut out = Vec::with_capacity(4 + body.len());
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}

/// C-46: decodes one complete frame. Oversized, truncated, trailing, invalid or unknown frames give E-19.
pub fn decode_frame<T: serde::de::DeserializeOwned>(buf: &[u8]) -> Result<T, IpcError> {
    let Some((prefix, body)) = buf.split_first_chunk::<4>() else {
        return Err(IpcError::new(
            IpcErrorKind::FrameInvalid,
            "truncated frame header",
        ));
    };
    let len = u32::from_le_bytes(*prefix) as usize;
    if len > MAX_BODY_BYTES {
        return Err(IpcError::new(
            IpcErrorKind::FrameInvalid,
            "frame body is larger than 1 MiB",
        ));
    }
    if body.len() != len {
        return Err(IpcError::new(
            IpcErrorKind::FrameInvalid,
            format!(
                "frame length {len} does not match the {} bytes present",
                body.len()
            ),
        ));
    }
    serde_json::from_slice(body)
        .map_err(|e| IpcError::new(IpcErrorKind::FrameInvalid, format!("invalid message: {e}")))
}

/// The default pipe name: it includes the user SID and the session id (A.5). `RPY_PIPE_NAME` is not read
/// here (C-80).
pub fn default_pipe_name() -> String {
    #[cfg(windows)]
    {
        let sid = crate::win::own_identity()
            .map(|i| i.user_sid)
            .unwrap_or_else(|_| "unknown".to_string());
        let sanitized: String = sid
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        format!("rpy-{sanitized}-s{}", crate::win::session_id())
    }
    #[cfg(not(windows))]
    {
        "rpy-default".to_string()
    }
}

/// A connection to the broker. Notifications that arrive while a request is waiting are kept for
/// `poll_notification`.
#[cfg_attr(not(windows), allow(dead_code))]
pub struct Client {
    file: File,
    pending: VecDeque<Response>,
    read_buf: Vec<u8>,
    broken: bool,
}

/// The `\\.\pipe\` path of a pipe name (accepts a full path or a bare name).
pub fn pipe_path(name: &str) -> String {
    if name.to_ascii_lowercase().starts_with(r"\\.\pipe\") {
        name.to_string()
    } else {
        format!(r"\\.\pipe\{name}")
    }
}

fn unavailable(detail: impl Into<String>) -> IpcError {
    IpcError::new(IpcErrorKind::BrokerUnavailable, detail)
}

/// Maximum number of queued push notifications kept in `Client::pending` (SEC-15).
const MAX_PENDING_NOTIFICATIONS: usize = 64;

impl Client {
    /// Connects as `kind`. The server must pass C-50 before anything is sent. Returns the client and the
    /// generation from `Welcome`.
    pub fn connect(
        pipe_name: &str,
        kind: ClientKind,
        timeout_ms: u32,
    ) -> Result<(Client, u64), IpcError> {
        Self::connect_expected(pipe_name, kind, timeout_ms, None)
    }

    /// Connects as `kind` and additionally verifies that the pipe server's executable image path
    /// matches `expected_exe` when provided (SEC-02).
    pub fn connect_expected(
        pipe_name: &str,
        kind: ClientKind,
        timeout_ms: u32,
        expected_exe: Option<&std::path::Path>,
    ) -> Result<(Client, u64), IpcError> {
        #[cfg(windows)]
        {
            connect_windows(pipe_name, kind, timeout_ms, expected_exe)
        }
        #[cfg(not(windows))]
        {
            let _ = (pipe_name, kind, timeout_ms, expected_exe);
            Err(unavailable("named pipes are available on Windows only"))
        }
    }

    /// Sends one request and waits up to `timeout_ms` for its reply (E-16 on timeout).
    pub fn request(&mut self, req: &Request, timeout_ms: u32) -> Result<Response, IpcError> {
        if self.broken {
            return Err(unavailable("pipe connection is broken after prior error"));
        }
        let frame = encode_frame(req)?;
        let deadline = Instant::now() + Duration::from_millis(u64::from(timeout_ms));
        if let Err(e) = write_all_deadline(&mut self.file, &frame, deadline) {
            self.broken = true;
            return Err(e);
        }
        loop {
            let frame = match read_frame_buffered(&mut self.file, &mut self.read_buf, deadline) {
                Ok(f) => f,
                Err(e) => {
                    self.broken = true;
                    return Err(e);
                }
            };
            let resp: Response = match decode_frame(&frame) {
                Ok(r) => r,
                Err(e) => {
                    self.broken = true;
                    return Err(e);
                }
            };
            if let Response::UserLayerChanged { .. } = resp {
                if self.pending.len() >= MAX_PENDING_NOTIFICATIONS {
                    self.pending.pop_front();
                }
                self.pending.push_back(resp);
                continue;
            }
            return Ok(resp);
        }
    }

    /// Returns the next notification without waiting, if one is queued or fully arrived.
    pub fn poll_notification(&mut self) -> Option<Response> {
        if let Some(r) = self.pending.pop_front() {
            return Some(r);
        }
        if self.broken {
            return None;
        }
        // Drain only bytes already buffered by the kernel pipe, never blocking.
        if let Ok(avail) = available(&self.file)
            && avail > 0
        {
            let cap = (MAX_BODY_BYTES + 4).saturating_sub(self.read_buf.len());
            let to_read = (avail as usize).min(cap);
            if to_read > 0 {
                let start = self.read_buf.len();
                self.read_buf.resize(start + to_read, 0);
                let deadline = Instant::now() + Duration::from_millis(5);
                match read_exact_deadline(&mut self.file, &mut self.read_buf[start..], deadline) {
                    Ok(()) => {}
                    Err(_) => {
                        self.read_buf.truncate(start);
                        self.broken = true;
                        return None;
                    }
                }
            }
        }
        if self.read_buf.len() < 4 {
            return None;
        }
        let len = u32::from_le_bytes([
            self.read_buf[0],
            self.read_buf[1],
            self.read_buf[2],
            self.read_buf[3],
        ]) as usize;
        if len > MAX_BODY_BYTES {
            self.broken = true;
            return None;
        }
        if self.read_buf.len() < 4 + len {
            return None;
        }
        let frame: Vec<u8> = self.read_buf.drain(..4 + len).collect();
        match decode_frame::<Response>(&frame) {
            Ok(r) => Some(r),
            Err(_) => {
                self.broken = true;
                None
            }
        }
    }
}

/// Bytes waiting in the pipe, without reading them.
#[cfg(windows)]
fn available(file: &File) -> std::io::Result<u32> {
    use std::os::windows::io::AsRawHandle;

    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Pipes::PeekNamedPipe;

    let handle = HANDLE(file.as_raw_handle());
    let mut total = 0u32;
    // SAFETY: `handle` is the live pipe handle of `file`; the out pointer is valid for the call.
    unsafe { PeekNamedPipe(handle, None, 0, None, Some(&mut total), None) }
        .map_err(|e| std::io::Error::other(format!("PeekNamedPipe: {e}")))?;
    Ok(total)
}

#[cfg(not(windows))]
fn available(_file: &File) -> std::io::Result<u32> {
    Ok(0)
}

#[cfg(windows)]
struct EventGuard(windows::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Drop for EventGuard {
    fn drop(&mut self) {
        // SAFETY: `self.0` was created by `CreateEventW` and is closed once here.
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

#[cfg(windows)]
fn wait_overlapped(
    handle: windows::Win32::Foundation::HANDLE,
    ov: &mut windows::Win32::System::IO::OVERLAPPED,
    event: windows::Win32::Foundation::HANDLE,
    deadline: Instant,
    label: &str,
) -> Result<u32, IpcError> {
    use windows::Win32::Foundation::WAIT_OBJECT_0;
    use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult};
    use windows::Win32::System::Threading::WaitForSingleObject;

    let left = deadline.saturating_duration_since(Instant::now());
    let ms = u32::try_from(left.as_millis()).unwrap_or(u32::MAX);
    // SAFETY: `event` is a valid manual-reset event handle; `ov` remains pinned on stack until completion/cancel.
    let wait = unsafe { WaitForSingleObject(event, ms) };
    if wait != WAIT_OBJECT_0 {
        // Cancel the pending I/O and wait for cancellation to complete before returning so `ov` and the buffer
        // are never accessed by the kernel after this stack frame returns. If the I/O completed before
        // CancelIoEx took effect, return those bytes so the stream stays synchronized.
        let mut transferred = 0u32;
        // SAFETY: `handle` and `ov` are valid for the duration of `CancelIoEx` and `GetOverlappedResult`.
        let res = unsafe {
            let _ = CancelIoEx(handle, Some(ov as *const _));
            GetOverlappedResult(handle, ov, &mut transferred, true)
        };
        if res.is_ok() && transferred > 0 {
            return Ok(transferred);
        }
        return Err(unavailable(format!("{label} timed out")));
    }
    let mut transferred = 0u32;
    // SAFETY: the event is signaled, so the overlapped operation has completed.
    unsafe { GetOverlappedResult(handle, ov, &mut transferred, false) }
        .map_err(|e| unavailable(format!("{label} failed: {e}")))?;
    Ok(transferred)
}

#[cfg(windows)]
fn write_all_deadline(file: &mut File, mut buf: &[u8], deadline: Instant) -> Result<(), IpcError> {
    use std::os::windows::io::AsRawHandle;

    use windows::Win32::Foundation::{ERROR_IO_PENDING, HANDLE};
    use windows::Win32::Storage::FileSystem::WriteFile;
    use windows::Win32::System::IO::OVERLAPPED;
    use windows::Win32::System::Threading::{CreateEventW, ResetEvent};
    use windows::core::HRESULT;

    let handle = HANDLE(file.as_raw_handle());
    // SAFETY: creates a manual-reset, initially unsignaled anonymous event.
    let event = EventGuard(
        unsafe { CreateEventW(None, true, false, None) }
            .map_err(|e| unavailable(format!("CreateEventW failed: {e}")))?,
    );
    while !buf.is_empty() {
        if Instant::now() >= deadline {
            return Err(unavailable("pipe write timed out"));
        }
        // SAFETY: reset manual-reset event before starting a new overlapped WriteFile.
        unsafe {
            let _ = ResetEvent(event.0);
        }
        let mut ov = OVERLAPPED {
            hEvent: event.0,
            ..Default::default()
        };
        // SAFETY: `handle` is an overlapped pipe handle; per Win32 spec, pass `None` for the byte-count
        // out-pointer and retrieve the count via `GetOverlappedResult` (SEC-11).
        let res = unsafe { WriteFile(handle, Some(buf), None, Some(&mut ov)) };
        let n = match res {
            Ok(()) => {
                let mut transferred = 0u32;
                // SAFETY: `WriteFile` completed synchronously on `ov`.
                unsafe {
                    windows::Win32::System::IO::GetOverlappedResult(
                        handle,
                        &ov,
                        &mut transferred,
                        false,
                    )
                }
                .map_err(|e| unavailable(format!("pipe write result failed: {e}")))?;
                transferred as usize
            }
            Err(e) if e.code() == HRESULT::from(ERROR_IO_PENDING) => {
                wait_overlapped(handle, &mut ov, event.0, deadline, "pipe write")? as usize
            }
            Err(e) => return Err(unavailable(format!("pipe write failed: {e}"))),
        };
        if n == 0 {
            return Err(unavailable("pipe write returned 0 bytes"));
        }
        buf = &buf[n..];
    }
    Ok(())
}

#[cfg(not(windows))]
fn write_all_deadline(file: &mut File, buf: &[u8], _deadline: Instant) -> Result<(), IpcError> {
    file.write_all(buf)
        .map_err(|e| unavailable(format!("pipe write failed: {e}")))
}

#[cfg(windows)]
fn read_exact_deadline(
    file: &mut File,
    mut buf: &mut [u8],
    deadline: Instant,
) -> Result<(), IpcError> {
    use std::os::windows::io::AsRawHandle;

    use windows::Win32::Foundation::{ERROR_IO_PENDING, HANDLE};
    use windows::Win32::Storage::FileSystem::ReadFile;
    use windows::Win32::System::IO::OVERLAPPED;
    use windows::Win32::System::Threading::{CreateEventW, ResetEvent};
    use windows::core::HRESULT;

    let handle = HANDLE(file.as_raw_handle());
    // SAFETY: creates a manual-reset, initially unsignaled anonymous event.
    let event = EventGuard(
        unsafe { CreateEventW(None, true, false, None) }
            .map_err(|e| unavailable(format!("CreateEventW failed: {e}")))?,
    );
    while !buf.is_empty() {
        if Instant::now() >= deadline {
            return Err(unavailable("request timed out"));
        }
        // SAFETY: reset manual-reset event before starting a new overlapped ReadFile.
        unsafe {
            let _ = ResetEvent(event.0);
        }
        let mut ov = OVERLAPPED {
            hEvent: event.0,
            ..Default::default()
        };
        // SAFETY: `handle` is an overlapped pipe handle; pass `None` for byte-count and query
        // `GetOverlappedResult` on synchronous completion (SEC-11).
        let res = unsafe { ReadFile(handle, Some(buf), None, Some(&mut ov)) };
        let n = match res {
            Ok(()) => {
                let mut transferred = 0u32;
                // SAFETY: `ReadFile` completed synchronously on `ov`.
                unsafe {
                    windows::Win32::System::IO::GetOverlappedResult(
                        handle,
                        &ov,
                        &mut transferred,
                        false,
                    )
                }
                .map_err(|e| unavailable(format!("pipe read result failed: {e}")))?;
                transferred as usize
            }
            Err(e) if e.code() == HRESULT::from(ERROR_IO_PENDING) => {
                wait_overlapped(handle, &mut ov, event.0, deadline, "pipe read")? as usize
            }
            Err(e) => return Err(unavailable(format!("pipe read failed: {e}"))),
        };
        if n == 0 {
            return Err(unavailable("pipe closed"));
        }
        buf = &mut buf[n..];
    }
    Ok(())
}

#[cfg(not(windows))]
fn read_exact_deadline(
    file: &mut File,
    buf: &mut [u8],
    _deadline: Instant,
) -> Result<(), IpcError> {
    file.read_exact(buf)
        .map_err(|e| unavailable(format!("pipe read failed: {e}")))
}

/// Reads one complete frame using any already-buffered bytes plus overlapped reads up to `deadline`.
fn read_frame_buffered(
    file: &mut File,
    read_buf: &mut Vec<u8>,
    deadline: Instant,
) -> Result<Vec<u8>, IpcError> {
    if read_buf.len() < 4 {
        let have = read_buf.len();
        read_buf.resize(4, 0);
        read_exact_deadline(file, &mut read_buf[have..4], deadline)?;
    }
    let len = u32::from_le_bytes([read_buf[0], read_buf[1], read_buf[2], read_buf[3]]) as usize;
    if len > MAX_BODY_BYTES {
        return Err(IpcError::new(
            IpcErrorKind::FrameInvalid,
            "frame body is larger than 1 MiB",
        ));
    }
    let total = 4 + len;
    if read_buf.len() < total {
        let have = read_buf.len();
        read_buf.resize(total, 0);
        read_exact_deadline(file, &mut read_buf[have..total], deadline)?;
    }
    Ok(read_buf.drain(..total).collect())
}

#[cfg(windows)]
fn connect_windows(
    pipe_name: &str,
    kind: ClientKind,
    timeout_ms: u32,
    expected_exe: Option<&std::path::Path>,
) -> Result<(Client, u64), IpcError> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;

    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{FILE_FLAG_OVERLAPPED, SECURITY_IDENTIFICATION};

    use crate::win;

    let path = pipe_path(pipe_name);
    let deadline = Instant::now() + Duration::from_millis(u64::from(timeout_ms));
    let file = loop {
        // TB-2 and C-50: SECURITY_IDENTIFICATION lets the server identify this client but not impersonate it. The
        // server identity check runs only after the open, so a squatting server must not get an impersonation
        // token from it.
        match std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(FILE_FLAG_OVERLAPPED.0)
            .security_qos_flags(SECURITY_IDENTIFICATION.0)
            .open(&path)
        {
            Ok(f) => break f,
            Err(e) if e.raw_os_error() == Some(231) => {
                // ERROR_PIPE_BUSY: every instance is connected. Wait for one to free up, within the budget.
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return Err(unavailable("pipe busy"));
                }
                let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
                let ms = u32::try_from(left.as_millis()).unwrap_or(u32::MAX);
                // SAFETY: `wide` is a NUL-terminated wide string that lives for the call.
                let waited = unsafe {
                    windows::Win32::System::Pipes::WaitNamedPipeW(
                        windows::core::PCWSTR(wide.as_ptr()),
                        ms.min(250),
                    )
                };
                if !waited.as_bool() {
                    std::thread::sleep(Duration::from_millis(10).min(left));
                }
            }
            Err(e) => return Err(unavailable(format!("no broker pipe: {e}"))),
        }
    };

    // C-50 / SEC-09: the server must run as this user, in this session, outside an AppContainer, at Medium IL+.
    let raw_handle = HANDLE(file.as_raw_handle());
    let server = win::pipe_server_identity(raw_handle)
        .map_err(|e| IpcError::new(IpcErrorKind::ServerIdentityInvalid, e.to_string()))?;
    let own = win::own_identity()
        .map_err(|e| IpcError::new(IpcErrorKind::ServerIdentityInvalid, e.to_string()))?;
    if !server.trusted_peer_of(&own) {
        return Err(IpcError::new(
            IpcErrorKind::ServerIdentityInvalid,
            "the pipe server is not this user's Medium-integrity process",
        ));
    }
    // SEC-02: when an expected broker executable path is provided, verify the pipe server's image path.
    if let Some(expected) = expected_exe {
        let actual = win::pipe_server_image_path(raw_handle)
            .map_err(|e| IpcError::new(IpcErrorKind::ServerIdentityInvalid, e.to_string()))?;
        if !win::paths_match_case_insensitive(&actual, expected) {
            return Err(IpcError::new(
                IpcErrorKind::ServerIdentityInvalid,
                "the pipe server executable does not match the installed broker",
            ));
        }
    }

    let mut client = Client {
        file,
        pending: VecDeque::new(),
        read_buf: Vec::new(),
        broken: false,
    };
    let left = deadline.saturating_duration_since(Instant::now());
    let budget = u32::try_from(left.as_millis()).unwrap_or(u32::MAX).max(1);
    let hello = Request::Hello {
        protocol: PROTOCOL_VERSION,
        kind,
    };
    match client.request(&hello, budget)? {
        Response::Welcome { generation, .. } => Ok((client, generation)),
        Response::Error { code } if code == "E-17" => Err(IpcError::new(
            IpcErrorKind::ProtocolMismatch,
            "the broker speaks another protocol version",
        )),
        Response::Error { code } => Err(unavailable(format!(
            "broker refused the connection ({code})"
        ))),
        other => Err(unavailable(format!("unexpected reply to Hello: {other:?}"))),
    }
}
