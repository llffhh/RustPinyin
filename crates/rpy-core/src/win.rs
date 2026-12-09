//! Windows process identity for the pipe checks (design.md C-48 and C-50).
//!
//! Everything here is `unsafe` Win32 calls wrapped in small functions. Each function frees what it
//! allocates. A process whose identity cannot be read is treated as not trusted.

use std::ffi::c_void;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, PSID, TOKEN_MANDATORY_LABEL,
    TOKEN_QUERY, TOKEN_USER, TokenIntegrityLevel, TokenIsAppContainer, TokenUser,
};
use windows::Win32::System::Pipes::{GetNamedPipeClientProcessId, GetNamedPipeServerProcessId};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, OpenProcess, OpenProcessToken,
    PROCESS_QUERY_LIMITED_INFORMATION,
};

use crate::ipc::{IpcError, IpcErrorKind};

/// Medium integrity level RID (SECURITY_MANDATORY_MEDIUM_RID).
pub const INTEGRITY_MEDIUM: u32 = 0x2000;

/// What a process token says about its owner (C-48, C-50).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessIdentity {
    /// The user SID in string form, for example `S-1-5-21-...`.
    pub user_sid: String,
    /// True when the process runs in an AppContainer.
    pub app_container: bool,
    /// The integrity level RID, for example 0x1000 (Low) or 0x2000 (Medium).
    pub integrity_rid: u32,
}

impl ProcessIdentity {
    /// C-48 / C-50: same user SID, not an AppContainer, Medium integrity or higher.
    pub fn trusted_peer_of(&self, own: &ProcessIdentity) -> bool {
        self.user_sid == own.user_sid
            && !self.app_container
            && self.integrity_rid >= INTEGRITY_MEDIUM
    }
}

fn io_failure(what: &str) -> IpcError {
    IpcError::new(IpcErrorKind::BrokerUnavailable, format!("{what} failed"))
}

/// Reads a token information class into a byte buffer (two calls: size, then data).
fn token_info(
    token: HANDLE,
    class: windows::Win32::Security::TOKEN_INFORMATION_CLASS,
) -> Result<Vec<u8>, IpcError> {
    let mut needed = 0u32;
    // SAFETY: a null buffer with length 0 only asks for the required size.
    let _ = unsafe { GetTokenInformation(token, class, None, 0, &mut needed) };
    if needed == 0 {
        return Err(io_failure("GetTokenInformation(size)"));
    }
    let mut buf = vec![0u8; needed as usize];
    // SAFETY: `buf` has exactly `needed` bytes and lives for the call.
    unsafe {
        GetTokenInformation(
            token,
            class,
            Some(buf.as_mut_ptr() as *mut c_void),
            needed,
            &mut needed,
        )
    }
    .map_err(|_| io_failure("GetTokenInformation"))?;
    Ok(buf)
}

/// Converts a SID to its string form and frees the Windows allocation.
fn sid_string(sid: PSID) -> Result<String, IpcError> {
    let mut out = windows::core::PWSTR::null();
    // SAFETY: `sid` points into a token buffer that is alive for the call.
    unsafe { ConvertSidToStringSidW(sid, &mut out) }
        .map_err(|_| io_failure("ConvertSidToStringSidW"))?;
    if out.is_null() {
        return Err(io_failure("ConvertSidToStringSidW"));
    }
    // SAFETY: on success `out` is a NUL-terminated wide string allocated by Windows.
    let s = unsafe { out.to_string() }.map_err(|_| io_failure("SID string"));
    // SAFETY: `out` was allocated with LocalAlloc and is freed exactly once here.
    unsafe {
        let _ = LocalFree(Some(HLOCAL(out.0 as *mut c_void)));
    }
    s
}

/// Reads the identity of the process that owns `token`.
fn identity_of_token(token: HANDLE) -> Result<ProcessIdentity, IpcError> {
    let user_buf = token_info(token, TokenUser)?;
    // SAFETY: TokenUser returns a TOKEN_USER at the start of the buffer, which is large enough.
    let user_sid = unsafe { (*(user_buf.as_ptr() as *const TOKEN_USER)).User.Sid };
    let user_sid = sid_string(user_sid)?;

    let ac_buf = token_info(token, TokenIsAppContainer)?;
    let app_container =
        ac_buf.len() >= 4 && u32::from_ne_bytes([ac_buf[0], ac_buf[1], ac_buf[2], ac_buf[3]]) != 0;

    let il_buf = token_info(token, TokenIntegrityLevel)?;
    // SAFETY: TokenIntegrityLevel returns a TOKEN_MANDATORY_LABEL at the start of the buffer.
    let label_sid = unsafe {
        (*(il_buf.as_ptr() as *const TOKEN_MANDATORY_LABEL))
            .Label
            .Sid
    };
    if label_sid.0.is_null() {
        return Err(io_failure("integrity label"));
    }
    // SAFETY: `label_sid` is a valid SID inside the buffer.
    let count = unsafe { *GetSidSubAuthorityCount(label_sid) };
    if count == 0 {
        return Err(io_failure("integrity label"));
    }
    // SAFETY: the index is within the sub-authority count.
    let rid = unsafe { *GetSidSubAuthority(label_sid, u32::from(count - 1)) };

    Ok(ProcessIdentity {
        user_sid,
        app_container,
        integrity_rid: rid,
    })
}

/// Identity of a process, by its pid.
fn identity_of_pid(pid: u32) -> Result<ProcessIdentity, IpcError> {
    // SAFETY: plain query; the handle is closed below on every path.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
        .map_err(|_| io_failure("OpenProcess"))?;
    let mut token = HANDLE::default();
    // SAFETY: `token` receives a token handle that is closed below.
    let opened = unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) };
    let result = match opened {
        Ok(()) => identity_of_token(token),
        Err(_) => Err(io_failure("OpenProcessToken")),
    };
    // SAFETY: both handles were returned by the calls above and are closed exactly once.
    unsafe {
        if !token.is_invalid() {
            let _ = CloseHandle(token);
        }
        let _ = CloseHandle(process);
    }
    result
}

/// The identity of the running process.
pub fn own_identity() -> Result<ProcessIdentity, IpcError> {
    let mut token = HANDLE::default();
    // SAFETY: the pseudo-handle needs no close; the token is closed below.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }
        .map_err(|_| io_failure("OpenProcessToken(self)"))?;
    let result = identity_of_token(token);
    // SAFETY: the token handle was returned by OpenProcessToken above.
    unsafe {
        let _ = CloseHandle(token);
    }
    result
}

/// The identity of the process serving the other end of `pipe` (C-50).
pub fn pipe_server_identity(pipe: HANDLE) -> Result<ProcessIdentity, IpcError> {
    let mut pid = 0u32;
    // SAFETY: `pipe` is a valid pipe handle owned by the caller.
    unsafe { GetNamedPipeServerProcessId(pipe, &mut pid) }
        .map_err(|_| io_failure("GetNamedPipeServerProcessId"))?;
    identity_of_pid(pid)
}

/// The identity of the process at the other end of `pipe` (C-48).
pub fn pipe_client_identity(pipe: HANDLE) -> Result<ProcessIdentity, IpcError> {
    let mut pid = 0u32;
    // SAFETY: `pipe` is a valid pipe handle owned by the caller.
    unsafe { GetNamedPipeClientProcessId(pipe, &mut pid) }
        .map_err(|_| io_failure("GetNamedPipeClientProcessId"))?;
    identity_of_pid(pid)
}

/// The terminal session id of the running process.
pub fn session_id() -> u32 {
    let mut sid = 0u32;
    // SAFETY: plain query with a valid out pointer.
    let _ = unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut sid) };
    sid
}
