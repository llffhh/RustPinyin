//! Windows process identity for the pipe checks (design.md C-48 and C-50).
//!
//! Everything here is `unsafe` Win32 calls wrapped in small functions. Each function frees what it
//! allocates. A process whose identity cannot be read is treated as not trusted.

use std::ffi::c_void;

use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, IsValidSid, PSID,
    RevertToSelf, TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TOKEN_USER, TokenIntegrityLevel,
    TokenIsAppContainer, TokenUser,
};
use windows::Win32::System::Pipes::{
    GetNamedPipeClientProcessId, GetNamedPipeServerProcessId, ImpersonateNamedPipeClient,
};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetCurrentThread, OpenProcess, OpenProcessToken,
    OpenThreadToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::core::HRESULT;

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
    if user_buf.len() < std::mem::size_of::<TOKEN_USER>() {
        return Err(io_failure("TokenUser buffer too small"));
    }
    // SAFETY: `user_buf` has at least `size_of::<TOKEN_USER>()` bytes; `read_unaligned` avoids alignment UB.
    let user_sid = unsafe { std::ptr::read_unaligned(user_buf.as_ptr() as *const TOKEN_USER) }
        .User
        .Sid;
    if user_sid.0.is_null() || !unsafe { IsValidSid(user_sid) }.as_bool() {
        return Err(io_failure("TokenUser SID"));
    }
    let user_sid = sid_string(user_sid)?;

    let ac_buf = token_info(token, TokenIsAppContainer)?;
    let app_container =
        ac_buf.len() >= 4 && u32::from_ne_bytes([ac_buf[0], ac_buf[1], ac_buf[2], ac_buf[3]]) != 0;

    let il_buf = token_info(token, TokenIntegrityLevel)?;
    if il_buf.len() < std::mem::size_of::<TOKEN_MANDATORY_LABEL>() {
        return Err(io_failure("TokenIntegrityLevel buffer too small"));
    }
    // SAFETY: `il_buf` has at least `size_of::<TOKEN_MANDATORY_LABEL>()` bytes; `read_unaligned` avoids alignment UB.
    let label_sid =
        unsafe { std::ptr::read_unaligned(il_buf.as_ptr() as *const TOKEN_MANDATORY_LABEL) }
            .Label
            .Sid;
    if label_sid.0.is_null() || !unsafe { IsValidSid(label_sid) }.as_bool() {
        return Err(io_failure("integrity label"));
    }
    // SAFETY: `label_sid` is validated above; check pointer non-nullness before dereference.
    let count_ptr = unsafe { GetSidSubAuthorityCount(label_sid) };
    if count_ptr.is_null() {
        return Err(io_failure("integrity label"));
    }
    // SAFETY: `count_ptr` is non-null and points into the validated SID inside `il_buf`.
    let count = unsafe { *count_ptr };
    if count == 0 {
        return Err(io_failure("integrity label"));
    }
    // SAFETY: the index is within the sub-authority count of the validated SID.
    let rid_ptr = unsafe { GetSidSubAuthority(label_sid, u32::from(count - 1)) };
    if rid_ptr.is_null() {
        return Err(io_failure("integrity label"));
    }
    // SAFETY: `rid_ptr` is non-null and points into the validated SID inside `il_buf`.
    let rid = unsafe { *rid_ptr };

    Ok(ProcessIdentity {
        user_sid,
        app_container,
        integrity_rid: rid,
    })
}

/// RAII guard that calls `RevertToSelf` when dropped.
struct RevertGuard;

impl Drop for RevertGuard {
    fn drop(&mut self) {
        // SAFETY: reverts thread impersonation started by `ImpersonateNamedPipeClient`.
        unsafe {
            let _ = RevertToSelf();
        }
    }
}

/// Reads the pipe client's token identity via `ImpersonateNamedPipeClient` + `OpenThreadToken` (C-48).
///
/// Works even when the client runs at High integrity (elevated) and the server runs at Medium integrity,
/// and avoids PID-reuse TOCTOU. Note that Windows requires at least one byte to have been read from `pipe`
/// before `ImpersonateNamedPipeClient` succeeds.
pub fn pipe_client_identity_impersonated(pipe: HANDLE) -> Result<ProcessIdentity, IpcError> {
    // SAFETY: `pipe` is a valid connected named-pipe handle owned by the caller.
    unsafe { ImpersonateNamedPipeClient(pipe) }
        .map_err(|_| io_failure("ImpersonateNamedPipeClient"))?;
    let _revert = RevertGuard;
    let mut token = HANDLE::default();
    // SAFETY: `GetCurrentThread()` is a pseudo-handle; `token` is closed below on success.
    unsafe { OpenThreadToken(GetCurrentThread(), TOKEN_QUERY, true, &mut token) }
        .map_err(|_| io_failure("OpenThreadToken"))?;
    let result = identity_of_token(token);
    // SAFETY: `token` was opened by `OpenThreadToken` above and is closed exactly once.
    unsafe {
        let _ = CloseHandle(token);
    }
    result
}

/// Identity of a process, by its pid. Returns `Ok(None)` when `OpenProcess` fails with `ERROR_ACCESS_DENIED`
/// (e.g., an elevated High-IL client inspected by a Medium-IL server).
fn identity_of_pid_opt(pid: u32) -> Result<Option<ProcessIdentity>, IpcError> {
    // SAFETY: plain query; the handle is closed below on every path.
    let process = match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
        Ok(h) => h,
        Err(e) if e.code() == HRESULT::from(ERROR_ACCESS_DENIED) => return Ok(None),
        Err(_) => return Err(io_failure("OpenProcess")),
    };
    let mut token = HANDLE::default();
    // SAFETY: `token` receives a token handle that is closed below.
    let opened = unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) };
    let result = match opened {
        Ok(()) => identity_of_token(token).map(Some),
        Err(e) if e.code() == HRESULT::from(ERROR_ACCESS_DENIED) => Ok(None),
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

/// Identity of a process, by its pid.
fn identity_of_pid(pid: u32) -> Result<ProcessIdentity, IpcError> {
    identity_of_pid_opt(pid)?.ok_or_else(|| io_failure("OpenProcess(access denied)"))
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

/// Pre-read check of the pipe client's identity (C-48). Returns `Ok(None)` when `OpenProcess` is denied
/// (for example, an elevated High-IL client), indicating the caller should verify via
/// [`pipe_client_identity_impersonated`] after reading the first frame.
pub fn pipe_client_identity_pre_read(pipe: HANDLE) -> Result<Option<ProcessIdentity>, IpcError> {
    if let Ok(id) = pipe_client_identity_impersonated(pipe) {
        return Ok(Some(id));
    }
    let mut pid = 0u32;
    // SAFETY: `pipe` is a valid pipe handle owned by the caller.
    unsafe { GetNamedPipeClientProcessId(pipe, &mut pid) }
        .map_err(|_| io_failure("GetNamedPipeClientProcessId"))?;
    identity_of_pid_opt(pid)
}

/// The identity of the process at the other end of `pipe` (C-48).
pub fn pipe_client_identity(pipe: HANDLE) -> Result<ProcessIdentity, IpcError> {
    if let Ok(id) = pipe_client_identity_impersonated(pipe) {
        return Ok(id);
    }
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
