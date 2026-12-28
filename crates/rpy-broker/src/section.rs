//! The published user layer (C-47): a read-only, session-local named section. Its owner is the broker's user, and
//! its DACL grants the owning user `SECTION_MAP_READ | READ_CONTROL` only (fix note 0005). Clients can map it
//! read-only, read its owner for the TIP's owner check (SEC-03), and cannot open it for writing, changing its
//! security, or deleting it.
//!
//! Names are unique within the process, so a create normally makes a new object. A name that is taken anyway
//! (a squatting process) either opens the existing object and sets `ERROR_ALREADY_EXISTS`, or, when that object's
//! DACL does not allow the full open, fails with `ERROR_ACCESS_DENIED`. Either way the object is not ours: it is
//! never written to, and the caller tries another name (C-47).

use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HLOCAL,
    INVALID_HANDLE_VALUE, LocalFree,
};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::System::Memory::{
    CreateFileMappingW, FILE_MAP_WRITE, MapViewOfFile, PAGE_READWRITE, UnmapViewOfFile,
};
use windows::core::{BOOL, HRESULT, HSTRING, PCWSTR};

/// `SECTION_MAP_READ`, the same bit as `FILE_MAP_READ`.
const SECTION_MAP_READ: u32 = 0x0004;

/// `READ_CONTROL` (winnt.h): the right to read the security descriptor. The TIP's owner check reads the section's
/// owner with `GetSecurityInfo`, which needs this right on the handle. It is the only right added to the DACL
/// (fix note 0005 R1, R3).
const READ_CONTROL: u32 = 0x0002_0000;

/// The rights the DACL grants the owning user and OWNER RIGHTS: map-read and READ_CONTROL, nothing else.
const CLIENT_RIGHTS: u32 = SECTION_MAP_READ | READ_CONTROL;

/// The process-wide sequence number in section names. Every name this process makes is different (C-47).
static NAME_SEQ: AtomicU64 = AtomicU64::new(0);

/// Why a section could not be created.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreateError {
    /// An object with this name already exists. It was closed and nothing was written to it.
    NameInUse,
    /// Any other failure: the descriptor, the object, or the mapping.
    Failed,
}

impl CreateError {
    /// The A.11 error code for this failure (E-06).
    pub fn code(self) -> &'static str {
        "E-06"
    }
}

/// A self-relative security descriptor from SDDL, freed on drop.
struct Descriptor(PSECURITY_DESCRIPTOR);

impl Descriptor {
    fn from_sddl(sddl: &str) -> Result<Descriptor, CreateError> {
        let sddl = HSTRING::from(sddl);
        let mut psd = PSECURITY_DESCRIPTOR::default();
        // SAFETY: `sddl` is a valid wide string; `psd` receives a descriptor that the guard frees.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &sddl,
                SDDL_REVISION_1,
                &mut psd,
                None,
            )
        }
        .map_err(|_| CreateError::Failed)?;
        Ok(Descriptor(psd))
    }
}

impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: the pointer came from ConvertStringSecurityDescriptorToSecurityDescriptorW and is freed once.
        unsafe {
            let _ = LocalFree(Some(HLOCAL(self.0.0)));
        }
    }
}

/// Creates the named section `name` holding `bytes`, with the read-only DACL in place from the start. Returns the
/// handle as an integer so the caller can keep it across threads.
///
/// The DACL is passed in `SECURITY_ATTRIBUTES`, so there is no window in which the section has default security.
/// The creator's handle keeps the access it asked for, so the bytes are written through it. Later opens by name
/// get only what the DACL grants. The earlier create-then-restrict sequence (`SetKernelObjectSecurity`) is gone:
/// it only existed because a colliding name could hand back another broker's section (C-47).
///
/// `owner_sid` is the broker's own user SID. It is set as the owner explicitly (`O:`), so the owner is the user
/// whatever the creating token's default owner is. For an elevated administrator that default is usually
/// BUILTIN\Administrators, and the TIP's owner check would then refuse the section (fix note 0005 R6, D-3).
pub fn create(name: &str, bytes: &[u8], owner_sid: &str) -> Result<isize, CreateError> {
    // The owner gets CLIENT_RIGHTS through its own ACE and the OWNER RIGHTS ACE (`OW`). The OWNER RIGHTS ACE replaces
    // the owner's implicit rights, so the owner does not get WRITE_DAC and cannot change the DACL (C-47). The only
    // right added is READ_CONTROL, which the TIP's owner check needs (fix note 0005 R3). Nothing else is granted, so
    // no client can write, extend, change the security or delete the section.
    // When running at Medium integrity or higher (production), also set `S:(ML;;NRNW;;;ME)` (NO_READ_UP |
    // NO_WRITE_UP) so Low-IL processes cannot read the user layer, READ_CONTROL included (C-47, C-48; fix note R4).
    let medium_or_higher = rpy_core::win::own_identity()
        .map(|i| i.integrity_rid >= rpy_core::win::INTEGRITY_MEDIUM)
        .unwrap_or(true);
    let sddl = if medium_or_higher {
        format!(
            "O:{owner_sid}D:(A;;0x{CLIENT_RIGHTS:08X};;;{owner_sid})(A;;0x{CLIENT_RIGHTS:08X};;;OW)S:(ML;;NRNW;;;ME)"
        )
    } else {
        format!(
            "O:{owner_sid}D:(A;;0x{CLIENT_RIGHTS:08X};;;{owner_sid})(A;;0x{CLIENT_RIGHTS:08X};;;OW)"
        )
    };
    let descriptor = Descriptor::from_sddl(&sddl)?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0.0,
        bInheritHandle: BOOL(0),
    };
    // The size is passed as two DWORDs, so no part of it is truncated (C-47). Both halves fit by construction.
    let size = u64::try_from(bytes.len()).map_err(|_| CreateError::Failed)?;
    let high = u32::try_from(size >> 32).map_err(|_| CreateError::Failed)?;
    let low = u32::try_from(size & 0xFFFF_FFFF).map_err(|_| CreateError::Failed)?;
    let name_w = HSTRING::from(name);
    // SAFETY: the name and the attributes live for the call; the handle is closed on every error path below.
    let created = unsafe {
        CreateFileMappingW(
            INVALID_HANDLE_VALUE,
            Some(&attributes as *const SECURITY_ATTRIBUTES),
            PAGE_READWRITE,
            high,
            low,
            PCWSTR(name_w.as_ptr()),
        )
    };
    let handle = match created {
        Ok(h) => h,
        // A name already taken by an object this user may not open fails with ACCESS_DENIED, because the existing
        // object's DACL applies. That is a collision too (C-47).
        Err(e) if e.code() == HRESULT::from(ERROR_ACCESS_DENIED) => {
            return Err(CreateError::NameInUse);
        }
        Err(_) => return Err(CreateError::Failed),
    };
    // SAFETY: reads this thread's last error, taken straight after the call that set it.
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        close_handle(handle);
        return Err(CreateError::NameInUse);
    }
    // SAFETY: the view covers exactly the `bytes.len()` bytes of the section just created, and is unmapped below.
    let written = unsafe {
        let view = MapViewOfFile(handle, FILE_MAP_WRITE, 0, 0, bytes.len());
        if view.Value.is_null() {
            false
        } else {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), view.Value as *mut u8, bytes.len());
            let _ = UnmapViewOfFile(view);
            true
        }
    };
    if !written {
        close_handle(handle);
        return Err(CreateError::Failed);
    }
    Ok(handle.0 as isize)
}

/// Closes a handle this module owns.
fn close_handle(handle: HANDLE) {
    // SAFETY: the handle was returned by CreateFileMappingW and is closed once by the caller.
    unsafe {
        let _ = CloseHandle(handle);
    }
}

/// Closes a section handle returned by `create`. The section goes away once every handle is closed.
pub fn close(handle: isize) {
    // SAFETY: `handle` came from `create` and is closed once, by the owner.
    unsafe {
        let _ = CloseHandle(HANDLE(handle as *mut c_void));
    }
}

/// Returns 64 bits of OS cryptographic randomness for unpredictable section names.
fn random_u64() -> u64 {
    let mut bytes = [0u8; 8];
    // SAFETY: `bytes` is a valid 8-byte stack buffer; `None` selects the system-preferred RNG.
    let ok = unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    if ok.is_ok() {
        u64::from_ne_bytes(bytes)
    } else {
        // Fallback mixes pointer address and monotonic counter if BCryptGenRandom ever fails.
        let addr = (&bytes as *const [u8; 8]) as u64;
        addr.rotate_left(17) ^ NAME_SEQ.load(Ordering::Relaxed)
    }
}

/// A section name unique and unpredictable to this process (C-47). The pid keeps the name readable in
/// diagnostics, the sequence number prevents same-process collisions, and the CSPRNG suffix prevents
/// squatting/DoS of predictable names.
pub fn name_for(pid: u32, generation: u64) -> String {
    let seq = NAME_SEQ.fetch_add(1, Ordering::Relaxed);
    let rand = random_u64();
    format!("Local\\rpy-layer-{pid}-{generation}-{seq}-{rand:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Memory::OpenFileMappingW;

    /// The current user's SID. The section owner must be a SID of this process's token (otherwise CreateFileMappingW
    /// refuses it), so the tests use the user SID the broker itself uses.
    fn own_sid() -> String {
        rpy_core::win::own_identity()
            .expect("the test process reads its own identity")
            .user_sid
    }

    /// Opens the section `name` by name with exactly `access`; the Win32 error on failure.
    fn open_by_name(name: &str, access: u32) -> windows::core::Result<HANDLE> {
        // SAFETY: the name is a valid wide string for the call; the caller closes the handle on success.
        unsafe { OpenFileMappingW(access, false, &HSTRING::from(name)) }
    }

    #[test]
    fn names_are_unique_within_the_process() {
        let a = name_for(std::process::id(), 1);
        let b = name_for(std::process::id(), 1);
        assert_ne!(a, b);
        assert!(a.starts_with(r"Local\rpy-layer-"));
    }

    #[test]
    fn creating_the_same_name_twice_fails_the_second_time() {
        let name = r"Local\rpy-layer-unit-same-name-test";
        let first = create(name, &[1, 2, 3], &own_sid()).expect("the first create succeeds");
        let second = create(name, &[9, 9, 9], &own_sid());
        assert_eq!(second, Err(CreateError::NameInUse));
        close(first);
    }

    #[test]
    fn the_owner_is_the_user_and_the_owner_can_read_its_owner() {
        // Fix note 0005 R1, R6: the TIP opens with map-read and READ_CONTROL, and the owner check reads the owner.
        let name = r"Local\rpy-layer-unit-owner-test";
        let created = create(name, &[1, 2, 3], &own_sid()).expect("the create succeeds");
        let handle = open_by_name(name, SECTION_MAP_READ | READ_CONTROL)
            .expect("the owner opens the section with map-read and READ_CONTROL");
        assert!(
            matches!(rpy_core::win::section_owner_matches_self(handle), Ok(true)),
            "the section owner is the user SID"
        );
        // SAFETY: `handle` came from OpenFileMappingW above and is closed once.
        unsafe {
            let _ = CloseHandle(handle);
        }
        close(created);
    }

    #[test]
    fn clients_cannot_open_the_section_for_writing_or_changing_it() {
        // Fix note 0005 R3: the only right added is READ_CONTROL. Each of these is refused with ACCESS_DENIED.
        let name = r"Local\rpy-layer-unit-no-write-rights-test";
        let created = create(name, &[1, 2, 3], &own_sid()).expect("the create succeeds");
        for access in [
            0x0002u32,   // SECTION_MAP_WRITE (FILE_MAP_WRITE)
            0x0010,      // SECTION_EXTEND_SIZE
            0x0004_0000, // WRITE_DAC
            0x0008_0000, // WRITE_OWNER
            0x0001_0000, // DELETE
        ] {
            match open_by_name(name, access) {
                Ok(handle) => {
                    // SAFETY: the unexpected handle is closed at once, before the failure is reported.
                    unsafe {
                        let _ = CloseHandle(handle);
                    }
                    panic!("access {access:#x} must be refused on the published section");
                }
                Err(e) => assert_eq!(
                    e.code(),
                    HRESULT::from(ERROR_ACCESS_DENIED),
                    "access {access:#x} is refused with ACCESS_DENIED"
                ),
            }
        }
        close(created);
    }

    #[test]
    fn a_colliding_create_does_not_write_into_the_existing_section() {
        let name = r"Local\rpy-layer-unit-no-write-test";
        let first = create(name, &[1, 2, 3], &own_sid()).expect("the first create succeeds");
        assert_eq!(
            create(name, &[9, 9, 9], &own_sid()),
            Err(CreateError::NameInUse)
        );
        // SAFETY: the view covers the three bytes of the section created above, and is unmapped below.
        let kept = unsafe {
            let view = windows::Win32::System::Memory::MapViewOfFile(
                HANDLE(first as *mut c_void),
                windows::Win32::System::Memory::FILE_MAP_READ,
                0,
                0,
                3,
            );
            let bytes = std::slice::from_raw_parts(view.Value as *const u8, 3).to_vec();
            let _ = UnmapViewOfFile(view);
            bytes
        };
        assert_eq!(kept, vec![1, 2, 3]);
        close(first);
    }

    #[test]
    fn create_error_code_is_e06() {
        assert_eq!(CreateError::NameInUse.code(), "E-06");
        assert_eq!(CreateError::Failed.code(), "E-06");
    }
}
