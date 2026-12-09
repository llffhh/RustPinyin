//! IPC protocol between the TIP / `rpy-ctl` and the broker (design.md A.5, C-46–C-50).
//!
//! Frames are a 4-byte little-endian body length and a UTF-8 JSON body of at most 1 MiB, with an external
//! `"type"` tag (C-46). The transport is a byte-mode named pipe. `Client` checks the server's identity
//! before it sends anything (C-50).

use std::collections::VecDeque;
use std::fmt;
use std::fs::File;
use std::io::{Read, Write};
use std::time::{Duration, Instant};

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
}

/// The `\\.\pipe\` path of a pipe name (accepts a full path or a bare name).
fn pipe_path(name: &str) -> String {
    if name.to_ascii_lowercase().starts_with(r"\\.\pipe\") {
        name.to_string()
    } else {
        format!(r"\\.\pipe\{name}")
    }
}

fn unavailable(detail: impl Into<String>) -> IpcError {
    IpcError::new(IpcErrorKind::BrokerUnavailable, detail)
}

impl Client {
    /// Connects as `kind`. The server must pass C-50 before anything is sent. Returns the client and the
    /// generation from `Welcome`.
    pub fn connect(
        pipe_name: &str,
        kind: ClientKind,
        timeout_ms: u32,
    ) -> Result<(Client, u64), IpcError> {
        #[cfg(windows)]
        {
            connect_windows(pipe_name, kind, timeout_ms)
        }
        #[cfg(not(windows))]
        {
            let _ = (pipe_name, kind, timeout_ms);
            Err(unavailable("named pipes are available on Windows only"))
        }
    }

    /// Sends one request and waits up to `timeout_ms` for its reply (E-16 on timeout).
    pub fn request(&mut self, req: &Request, timeout_ms: u32) -> Result<Response, IpcError> {
        let frame = encode_frame(req)?;
        self.file
            .write_all(&frame)
            .map_err(|e| unavailable(format!("pipe write failed: {e}")))?;
        let deadline = Instant::now() + Duration::from_millis(u64::from(timeout_ms));
        loop {
            let frame = read_frame(&mut self.file, Some(deadline))?;
            let resp: Response = decode_frame(&frame)?;
            if let Response::UserLayerChanged { .. } = resp {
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
        match available(&self.file) {
            Ok(n) if n >= 4 => {}
            _ => return None,
        }
        let frame = read_frame(&mut self.file, None).ok()?;
        decode_frame::<Response>(&frame).ok()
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

/// Reads one complete frame, waiting for its header until `deadline` (no wait when `None`).
fn read_frame(file: &mut File, deadline: Option<Instant>) -> Result<Vec<u8>, IpcError> {
    loop {
        let n = available(file).map_err(|e| unavailable(format!("pipe failed: {e}")))?;
        if n >= 4 {
            break;
        }
        match deadline {
            Some(d) if Instant::now() < d => std::thread::sleep(Duration::from_millis(1)),
            Some(_) => return Err(unavailable("request timed out")),
            None => return Err(unavailable("no frame waiting")),
        }
    }
    let mut len_bytes = [0u8; 4];
    file.read_exact(&mut len_bytes)
        .map_err(|e| unavailable(format!("pipe read failed: {e}")))?;
    let len = u32::from_le_bytes(len_bytes) as usize;
    if len > MAX_BODY_BYTES {
        return Err(IpcError::new(
            IpcErrorKind::FrameInvalid,
            "frame body is larger than 1 MiB",
        ));
    }
    let mut frame = Vec::with_capacity(4 + len);
    frame.extend_from_slice(&len_bytes);
    frame.resize(4 + len, 0);
    file.read_exact(&mut frame[4..])
        .map_err(|e| unavailable(format!("pipe read failed: {e}")))?;
    Ok(frame)
}

#[cfg(windows)]
fn connect_windows(
    pipe_name: &str,
    kind: ClientKind,
    timeout_ms: u32,
) -> Result<(Client, u64), IpcError> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;

    use windows::Win32::Foundation::HANDLE;

    use crate::win;

    let path = pipe_path(pipe_name);
    let deadline = Instant::now() + Duration::from_millis(u64::from(timeout_ms));
    let file = loop {
        // TB-2 and C-50: SECURITY_IDENTIFICATION lets the server identify this client but not impersonate it. The
        // server identity check runs only after the open, so a squatting server must not get an impersonation
        // token from it. The real broker never impersonates, so this changes nothing for it.
        match std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .security_qos_flags(windows::Win32::Storage::FileSystem::SECURITY_IDENTIFICATION.0)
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
                let _ = unsafe {
                    windows::Win32::System::Pipes::WaitNamedPipeW(
                        windows::core::PCWSTR(wide.as_ptr()),
                        ms.min(250),
                    )
                };
            }
            Err(e) => return Err(unavailable(format!("no broker pipe: {e}"))),
        }
    };

    // C-50: the server must run as this user, outside an AppContainer, at Medium integrity or higher.
    let server = win::pipe_server_identity(HANDLE(file.as_raw_handle()))
        .map_err(|e| IpcError::new(IpcErrorKind::ServerIdentityInvalid, e.to_string()))?;
    let own = win::own_identity()
        .map_err(|e| IpcError::new(IpcErrorKind::ServerIdentityInvalid, e.to_string()))?;
    if !server.trusted_peer_of(&own) {
        return Err(IpcError::new(
            IpcErrorKind::ServerIdentityInvalid,
            "the pipe server is not this user's Medium-integrity process",
        ));
    }

    let mut client = Client {
        file,
        pending: VecDeque::new(),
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
