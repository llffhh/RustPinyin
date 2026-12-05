//! The published user layer (C-47): a read-only, session-local named section. Its DACL grants the owning
//! user `SECTION_MAP_READ` only, so clients can map it read-only and cannot open it for writing.

use std::ffi::c_void;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, INVALID_HANDLE_VALUE, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, SetKernelObjectSecurity,
};
use windows::Win32::System::Memory::{
    CreateFileMappingW, FILE_MAP_WRITE, MapViewOfFile, PAGE_READWRITE, UnmapViewOfFile,
};
use windows::core::{HSTRING, PCWSTR};

/// `SECTION_MAP_READ`, the same bit as `FILE_MAP_READ`.
const SECTION_MAP_READ: u32 = 0x0004;

/// Creates the named section `name` holding `bytes`, then restricts its DACL to `owner_sid` with
/// `SECTION_MAP_READ` only. Returns the handle as an integer so the caller can keep it across threads.
/// Errors carry the A.11 code (E-06).
///
/// The section is created with the default security, written through the creator's handle, and only then
/// given the read-only DACL. Creating it with the restricted DACL in place failed intermittently with
/// `ERROR_ACCESS_DENIED`, so the restriction is applied after the bytes are in place. The creator's handle
/// keeps the access it was opened with; the DACL governs every later open by name.
pub fn create(name: &str, bytes: &[u8], owner_sid: &str) -> Result<isize, &'static str> {
    let sddl = HSTRING::from(format!("D:(A;;0x{SECTION_MAP_READ:04X};;;{owner_sid})"));
    let mut psd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: `sddl` is a valid wide string; `psd` receives a descriptor that is freed below.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(&sddl, SDDL_REVISION_1, &mut psd, None)
    }
    .map_err(|_| "E-06")?;
    let size = bytes.len();
    let name_w = HSTRING::from(name);
    // SAFETY: the name lives for the call; the handle is closed by `close` or on every error path below.
    let created = unsafe {
        CreateFileMappingW(
            INVALID_HANDLE_VALUE,
            None,
            PAGE_READWRITE,
            0,
            size as u32,
            PCWSTR(name_w.as_ptr()),
        )
    };
    let handle = match created {
        Ok(h) => h,
        Err(_) => {
            free_descriptor(psd);
            return Err("E-06");
        }
    };
    // SAFETY: the view covers exactly `size` bytes of the section just created, and is unmapped below.
    let written = unsafe {
        let view = MapViewOfFile(handle, FILE_MAP_WRITE, 0, 0, size);
        if view.Value.is_null() {
            false
        } else {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), view.Value as *mut u8, size);
            let _ = UnmapViewOfFile(view);
            true
        }
    };
    // SAFETY: `handle` is the section created above, and the creator holds WRITE_DAC on it.
    let restricted = written
        && unsafe { SetKernelObjectSecurity(handle, DACL_SECURITY_INFORMATION, psd).is_ok() };
    free_descriptor(psd);
    if !restricted {
        // SAFETY: `handle` is owned here and closed exactly once.
        unsafe {
            let _ = CloseHandle(handle);
        }
        return Err("E-06");
    }
    Ok(handle.0 as isize)
}

/// Frees a descriptor produced by `ConvertStringSecurityDescriptorToSecurityDescriptorW`.
fn free_descriptor(psd: PSECURITY_DESCRIPTOR) {
    // SAFETY: `psd` came from ConvertStringSecurityDescriptorToSecurityDescriptorW and is freed once.
    unsafe {
        let _ = LocalFree(Some(HLOCAL(psd.0)));
    }
}

/// Closes a section handle returned by `create`. The section goes away once every handle is closed.
pub fn close(handle: isize) {
    // SAFETY: `handle` came from `create` and is closed once, by the owner.
    unsafe {
        let _ = CloseHandle(HANDLE(handle as *mut c_void));
    }
}

/// A section name unique to this broker process and generation (C-47).
pub fn name_for(pid: u32, generation: u64, nanos: u128) -> String {
    format!("Local\\rpy-layer-{pid}-{generation}-{nanos}")
}
