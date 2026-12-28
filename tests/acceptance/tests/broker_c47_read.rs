//! Acceptance tests: the owning user's read of the published user-layer section, with the TIP's own open, owner
//! check and map sequence (fix note 0005, `fix_notes/0005-c47-user-layer-read-control.md` §3, §6). Covers C-47
//! (1st and 4th bullets: owner-only, read-only, clients map the section and read it), with INV-07 and R-04 as
//! consequences. Windows-only. Written by the Reviewer (Fix path step 2); locked.
//!
//! The broker runs in-process with `rpy_broker::start` on a unique pipe and temporary directories (design.md
//! B.7), so the test process is the section's owning user. Every failure message names the step that failed
//! (open denied, owner query failed, owner mismatch, map, decode), the Win32 error and `is_elevated()`, because an
//! elevated test process makes the in-process broker's sections owned by BUILTIN\Administrators unless R6 holds
//! (fix note §6, "Elevation caution").
//!
//! Default suite (fix note §6 tests 1, 3-6, plus the R6 owner check):
//! - `c47_owner_can_open_with_read_control_and_owner_check_passes` (test 1; R1, R3; red before the fix)
//! - `c47_published_section_owner_is_the_user` (R6, D-3; red before the fix)
//! - `c47_owner_check_fails_closed_without_read_control` (test 3; R2; guard)
//! - `c47_section_denies_write_and_security_changes` (test 4; R3; guard)
//! - `c47_low_integrity_cannot_open_section` (test 5; R4; guard; uses `rpy-acc-helper section`)
//! - `c47_owner_check_rejects_foreign_owner` (test 6; R2; guard; needs an elevated test process, INCONCLUSIVE
//!   otherwise)
//!
//! Seam tests (fix note §6 test 2, D-2 option B). `#[ignore]`d like `tip_unload.rs`; CI runs them with
//! `--ignored` in the seam step, with `RPY_SEAM_DLL` set to the `test-seam` build of `rpy_tip.dll`:
//! - `c47_tip_reads_published_user_layer` (test 2; R1, R2, R5; red before the fix)
//! - `c47_tip_read_needs_only_map_read_and_read_control` (test 2, R5 part; red before the fix)
//! - `c47_tip_read_rejects_foreign_owner` (test 6, seam part; R2; guard; elevated only)
//!
//! The seam export, pinned here (fix note §6 test 2). It exists only in a DLL built with the `rpy-tip` cargo
//! feature `test-seam`; `build.rs` lists it in the DEF file only when the feature is on, and the locked test
//! `a6_release_dll_has_no_test_seam` checks the release DLL does not export it:
//!
//! ```text
//! extern "system" fn RpyTestReadUserLayer(
//!     name: *const u16,   // NUL-terminated UTF-16 section name, as in Response::UserLayer { mapping, .. }
//!     size: u64,          // as in Response::UserLayer { size, .. }
//!     out: *mut u8,       // receives the bytes the read copied from the section
//!     out_cap: usize,     // capacity of `out` in bytes
//!     out_len: *mut usize // receives the number of bytes written to `out`
//! ) -> i32
//! ```
//!
//! - It reads `(name, size)` through the same function that `BrokerLink::user_layer` uses for a
//!   `Response::UserLayer { mapping, size, .. }` reply (in 0.1.1: `read_section(&mapping, size)` followed by
//!   `data::user_layer`): the same open with the same access rights, the same owner check, the same read-only map,
//!   the same copy and the same decode. It has no open, owner check, map or decode of its own, and asks for no
//!   other access. It does not connect to a broker and does not touch any `BrokerLink`.
//! - Returns 0 when the read and the decode succeed. Then the bytes the read copied (exactly `size` bytes) are in
//!   `out[..size]` and `*out_len == size`.
//! - Otherwise returns the number of the E-code the read or the decode produced (3 for `E-03`, 4 for `E-04`, 5 for
//!   `E-05`, ...) and sets `*out_len = 0`.
//! - Returns E_INVALIDARG (`0x80070057`) before any read when `name` or `out_len` is null, when `out` is null and
//!   `out_cap > 0`, or when `out_cap < size` (and sets `*out_len = 0` when `out_len` is not null). Returns E_FAIL
//!   (`0x80004005`) when the export panics (C-68).
#![cfg(windows)]

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use rpy_acceptance::win::*;
use rpy_acceptance::*;
use rpy_core::ipc::{Client, Request, Response};
use rpy_dict::CompiledLexicon;
use rpy_engine::{LexiconSource, SyllablePattern};
use windows::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, HLOCAL, INVALID_HANDLE_VALUE, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1,
    SE_KERNEL_OBJECT,
};
use windows::Win32::Security::{OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Memory::{
    CreateFileMappingW, FILE_MAP_READ, FILE_MAP_WRITE, MapViewOfFile, OpenFileMappingW, PAGE_READWRITE, UnmapViewOfFile,
};
use windows::core::{BOOL, HSTRING, PCSTR, PCWSTR, PWSTR};

const SEC: Duration = Duration::from_secs(1);

// Section and standard access rights (winnt.h).
const SECTION_MAP_WRITE: u32 = 0x0002;
const SECTION_MAP_READ: u32 = 0x0004;
const SECTION_EXTEND_SIZE: u32 = 0x0010;
const DELETE: u32 = 0x0001_0000;
const READ_CONTROL: u32 = 0x0002_0000;
const WRITE_DAC: u32 = 0x0004_0000;
const WRITE_OWNER: u32 = 0x0008_0000;

const ERROR_FILE_NOT_FOUND: u32 = 2;
const ERROR_ACCESS_DENIED: u32 = 5;
const ERROR_ALREADY_EXISTS: u32 = 183;

/// BUILTIN\Administrators, the default owner of objects an elevated administrator creates (fix note §3 R6, §8).
const SID_ADMINISTRATORS: &str = "S-1-5-32-544";

/// The word learned in every test, and its syllables.
const WORD: &str = "你好";
const WORD_PINYIN: &str = "ni hao";

/// The seam export (fix note §6 test 2), pinned in the module docs above.
const SEAM_READ_USER_LAYER: &str = "RpyTestReadUserLayer";
const E_INVALIDARG: i32 = 0x8007_0057u32 as i32;

// ----------------------------------------------------------------------------- diagnostics

/// The context every failure message carries (fix note §6, "Elevation caution").
fn context() -> String {
    format!("is_elevated()={}, test user SID {}", is_elevated(), user_sid())
}

/// The Win32 error code inside a `windows` error (the low word of a FACILITY_WIN32 HRESULT).
fn win32(e: &windows::core::Error) -> u32 {
    let hr = e.code().0 as u32;
    if hr & 0xFFFF_0000 == 0x8007_0000 {
        hr & 0xFFFF
    } else {
        hr
    }
}

fn describe_win32(code: u32) -> String {
    match code {
        ERROR_FILE_NOT_FOUND => "2 (ERROR_FILE_NOT_FOUND)".into(),
        ERROR_ACCESS_DENIED => "5 (ERROR_ACCESS_DENIED)".into(),
        other => format!("{other} ({other:#x})"),
    }
}

/// A section handle opened by this test, closed on drop.
struct Section(HANDLE);

impl Drop for Section {
    fn drop(&mut self) {
        // SAFETY: the handle came from OpenFileMappingW or CreateFileMappingW and is closed once.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Opens the named section with exactly `access`; the Win32 error on failure.
fn open(name: &str, access: u32) -> Result<Section, u32> {
    // SAFETY: the name is a valid wide string for the call; the handle is owned by `Section`.
    unsafe { OpenFileMappingW(access, false, &HSTRING::from(name)) }
        .map(Section)
        .map_err(|e| win32(&e))
}

/// The owner SID of a section, as a string, read with `GetSecurityInfo` (the handle needs READ_CONTROL).
fn owner_of(h: &Section) -> Result<String, u32> {
    let mut owner = PSID::default();
    let mut sd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: `h.0` is a live section handle; `sd` is freed with LocalFree below.
    let err = unsafe {
        GetSecurityInfo(
            h.0,
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            Some(&mut owner),
            None,
            None,
            None,
            Some(&mut sd),
        )
    };
    if err.0 != 0 {
        return Err(err.0);
    }
    let mut s = PWSTR::null();
    // SAFETY: `owner` points into `sd`, alive until it is freed below; `s` is freed with LocalFree.
    unsafe {
        let r = ConvertSidToStringSidW(owner, &mut s).map_err(|e| win32(&e));
        let text = r.map(|()| s.to_string().unwrap_or_default());
        if !s.is_null() {
            let _ = LocalFree(Some(HLOCAL(s.0 as *mut c_void)));
        }
        let _ = LocalFree(Some(HLOCAL(sd.0)));
        text
    }
}

/// Maps `size` bytes of the section read-only and copies them (volatile reads, as the TIP does).
fn map_copy(h: &Section, size: usize) -> Result<Vec<u8>, u32> {
    // SAFETY: a read-only view of `size` bytes, unmapped before returning.
    unsafe {
        let view = MapViewOfFile(h.0, FILE_MAP_READ, 0, 0, size);
        if view.Value.is_null() {
            return Err(GetLastError().0);
        }
        let src = view.Value as *const u8;
        let bytes = (0..size).map(|i| std::ptr::read_volatile(src.add(i))).collect();
        let _ = UnmapViewOfFile(view);
        Ok(bytes)
    }
}

/// Which step of the TIP's sequence (fix note §1: open with map-read plus READ_CONTROL, owner check) fails for
/// this test process on the section `name`. Used in failure messages only.
fn diagnose(name: &str) -> String {
    let read_only = match open(name, SECTION_MAP_READ) {
        Ok(_) => "open with FILE_MAP_READ only: ok".to_string(),
        Err(e) => format!("open with FILE_MAP_READ only: failed, Win32 {}", describe_win32(e)),
    };
    let tip = match open(name, SECTION_MAP_READ | READ_CONTROL) {
        Err(e) => format!(
            "step failed: open denied (FILE_MAP_READ | READ_CONTROL), Win32 {}",
            describe_win32(e)
        ),
        Ok(h) => match (owner_of(&h), rpy_core::win::section_owner_matches_self(h.0)) {
            (Ok(owner), Ok(true)) => format!("open and owner check both pass here (owner {owner})"),
            (Ok(owner), Ok(false)) => format!("step failed: owner mismatch: section owner {owner}"),
            (Ok(owner), Err(e)) => {
                format!("step failed: owner check error {} (owner read here: {owner})", e.id())
            }
            (Err(w), _) => format!(
                "step failed: owner query failed (GetSecurityInfo), Win32 {}",
                describe_win32(w)
            ),
        },
    };
    format!("{read_only}; {tip}; {}", context())
}

// ----------------------------------------------------------------------------- the published layer

/// The section name and size of the layer the broker published after learning `WORD`.
fn learned_layer(b: &TestBroker) -> (Client, String, u64) {
    let mut tip = b.tip();
    let g0 = match req(&mut tip, &Request::GetUserLayer) {
        Response::UserLayer { generation, .. } => generation,
        other => panic!("C-47: GetUserLayer answers UserLayer, got {other:?}"),
    };
    let r = req(
        &mut tip,
        &Request::Learn {
            record: wire(WORD, WORD_PINYIN),
        },
    );
    assert!(matches!(r, Response::Ok), "setup: Learn {WORD}: expected Ok, got {r:?}");
    let mut found = None;
    let ok = wait_until(2 * SEC, || match req(&mut tip, &Request::GetUserLayer) {
        Response::UserLayer {
            generation,
            mapping,
            size,
        } if generation > g0 => {
            found = Some((mapping, size));
            true
        }
        _ => false,
    });
    assert!(ok, "setup (C-47): a new generation is published within 2 s of Learn");
    let (mapping, size) = found.unwrap();
    assert!(size > 0, "setup (C-47): the published layer is not empty");
    assert!(
        mapping.starts_with(r"Local\rpy-"),
        "setup (C-47): the section name has the Local\\rpy- form, got {mapping}"
    );
    (tip, mapping, size)
}

/// Guard precondition: the section exists and this process can open it with FILE_MAP_READ, as the locked
/// `read_mapping` does. Without it, a denial further on could come from a wrong name instead of the DACL.
#[track_caller]
fn assert_section_exists(name: &str) {
    if let Err(e) = open(name, SECTION_MAP_READ) {
        panic!(
            "guard precondition (C-47): the section {name} opens with FILE_MAP_READ; it failed with Win32 {}; {}",
            describe_win32(e),
            context()
        );
    }
}

/// The texts of a decoded user layer for the syllables the tests learn.
fn texts_in(bytes: Vec<u8>, what: &str) -> Vec<String> {
    let l = CompiledLexicon::from_bytes(bytes)
        .unwrap_or_else(|e| panic!("C-47 ({what}): the bytes decode as a .rpylex, got Err({})", e.id()));
    assert_eq!(
        l.meta().kind,
        rpy_dict::DataKind::UserLayer,
        "C-47 ({what}): a UserLayer"
    );
    let pat: Vec<_> = syls(WORD_PINYIN)
        .into_iter()
        .map(|s| SyllablePattern::AnyOf(vec![s]))
        .collect();
    let mut out = Vec::new();
    l.lookup(&pat, &mut out);
    out.into_iter().map(|e| e.text).collect()
}

// ----------------------------------------------------------------------------- sections made by the test

/// A section this test creates with its own security descriptor (SDDL), holding `bytes`. The creator's handle has
/// full access whatever the DACL says, so the bytes are written through it; opens by name get only what the DACL
/// grants. Err is the Win32 error of the step that failed.
fn create_section(sddl: &str, bytes: &[u8]) -> Result<(Section, String), (String, u32)> {
    let name = format!(r"Local\rpy-acc-{}", unique_suffix());
    let mut psd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: the SDDL is a valid wide string; `psd` is freed with LocalFree below.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(&HSTRING::from(sddl), SDDL_REVISION_1, &mut psd, None)
    }
    .map_err(|e| {
        (
            "ConvertStringSecurityDescriptorToSecurityDescriptorW".to_string(),
            win32(&e),
        )
    })?;
    let sa = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: psd.0,
        bInheritHandle: BOOL(0),
    };
    let name_w = HSTRING::from(name.as_str());
    // SAFETY: the attributes and the name live for the call.
    let created = unsafe {
        CreateFileMappingW(
            INVALID_HANDLE_VALUE,
            Some(&sa as *const SECURITY_ATTRIBUTES),
            PAGE_READWRITE,
            0,
            bytes.len() as u32,
            PCWSTR(name_w.as_ptr()),
        )
    };
    // SAFETY: read straight after the call that set it.
    let last = unsafe { GetLastError() }.0;
    // SAFETY: `psd` came from the conversion above and is freed once.
    unsafe {
        let _ = LocalFree(Some(HLOCAL(psd.0)));
    }
    let h = Section(created.map_err(|e| ("CreateFileMappingW".to_string(), win32(&e)))?);
    if last == ERROR_ALREADY_EXISTS {
        return Err(("CreateFileMappingW (name already exists)".to_string(), last));
    }
    // SAFETY: the view covers the `bytes.len()` bytes of the section created above and is unmapped below.
    unsafe {
        let view = MapViewOfFile(h.0, FILE_MAP_WRITE, 0, 0, bytes.len());
        if view.Value.is_null() {
            return Err(("MapViewOfFile(FILE_MAP_WRITE)".to_string(), GetLastError().0));
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), view.Value as *mut u8, bytes.len());
        let _ = UnmapViewOfFile(view);
    }
    Ok((h, name))
}

/// A valid user layer holding `WORD`: the bytes the broker published, read with FILE_MAP_READ as the locked
/// `read_mapping` does.
fn learned_layer_bytes(b: &TestBroker) -> Vec<u8> {
    let (_tip, name, size) = learned_layer(b);
    assert_section_exists(&name);
    let bytes = read_mapping(&name, size as usize);
    assert!(
        texts_in(bytes.clone(), "setup").contains(&WORD.to_string()),
        "setup (C-47): the published layer holds {WORD}"
    );
    bytes
}

/// The DACL every test-made section uses: the test user and OWNER RIGHTS get map-read plus READ_CONTROL and
/// nothing else. The OWNER RIGHTS ACE removes the owner's implicit READ_CONTROL and WRITE_DAC, as in the broker's
/// DACL, so the owner gets exactly these two rights too.
fn user_read_dacl() -> String {
    let mask = SECTION_MAP_READ | READ_CONTROL;
    format!("D:(A;;0x{mask:X};;;{})(A;;0x{mask:X};;;OW)", user_sid())
}

// ----------------------------------------------------------------------------- fix note §6 test 1

/// C-47 (fix note 0005 §3 R1, R3; §6 test 1). The owning user opens the published section by name with
/// FILE_MAP_READ | READ_CONTROL, the shared owner check `rpy_core::win::section_owner_matches_self` returns
/// `Ok(true)`, and the section maps read-only and decodes to a layer holding the learned word.
/// Red before the fix: the open is denied (no ACE grants READ_CONTROL). Limit: this checks the broker side and the
/// shared owner check, not the TIP's own code; `c47_tip_reads_published_user_layer` does that.
#[test]
fn c47_owner_can_open_with_read_control_and_owner_check_passes() {
    let b = TestBroker::start();
    let (_tip, name, size) = learned_layer(&b);
    assert_section_exists(&name);
    let h = open(&name, SECTION_MAP_READ | READ_CONTROL).unwrap_or_else(|e| {
        panic!(
            "C-47 (fix note 0005 R1, R3): step failed: open denied. The owning user opens the published section \
             {name} with FILE_MAP_READ | READ_CONTROL; Win32 {}; {}",
            describe_win32(e),
            context()
        )
    });
    match rpy_core::win::section_owner_matches_self(h.0) {
        Ok(true) => {}
        Ok(false) => panic!(
            "C-47 (fix note 0005 R1, R6): step failed: owner mismatch. section_owner_matches_self is Ok(false): \
             section owner {:?}; {}",
            owner_of(&h),
            context()
        ),
        Err(e) => panic!(
            "C-47 (fix note 0005 R1): step failed: owner check error {} on a handle with READ_CONTROL \
             (GetSecurityInfo: {:?}); {}",
            e.id(),
            owner_of(&h).map_err(describe_win32),
            context()
        ),
    }
    let bytes = map_copy(&h, size as usize).unwrap_or_else(|e| {
        panic!(
            "C-47: step failed: map read-only ({size} bytes), Win32 {}; {}",
            describe_win32(e),
            context()
        )
    });
    assert!(
        texts_in(bytes, "test 1").contains(&WORD.to_string()),
        "C-47: the layer read through the owner-checked handle holds the learned {WORD}"
    );
}

// ----------------------------------------------------------------------------- R6

/// C-47 (fix note 0005 §3 R6, D-3). The published section's owner is the broker's user SID (here the test
/// process's user, because the broker runs in-process), whatever the token's default owner is. Read with
/// GetSecurityInfo on a handle opened with FILE_MAP_READ | READ_CONTROL, as the TIP opens it.
/// Red before the fix: the open is denied. After a fix without R6, it stays red in an elevated test process
/// (owner BUILTIN\Administrators).
#[test]
fn c47_published_section_owner_is_the_user() {
    let b = TestBroker::start();
    let (_tip, name, _size) = learned_layer(&b);
    assert_section_exists(&name);
    let h = open(&name, SECTION_MAP_READ | READ_CONTROL).unwrap_or_else(|e| {
        panic!(
            "C-47 (fix note 0005 R6): step failed: open denied. FILE_MAP_READ | READ_CONTROL on {name}; Win32 {}; \
             {}",
            describe_win32(e),
            context()
        )
    });
    let owner = owner_of(&h).unwrap_or_else(|e| {
        panic!(
            "C-47 (fix note 0005 R6): step failed: owner query failed. GetSecurityInfo(OWNER) on a handle with \
             READ_CONTROL; Win32 {}; {}",
            describe_win32(e),
            context()
        )
    });
    let user = user_sid();
    assert_eq!(
        owner,
        user,
        "C-47 (fix note 0005 R6): step failed: owner mismatch. The section's owner is the user SID {user}, got \
         {owner}{}; {}",
        if owner == SID_ADMINISTRATORS {
            " (BUILTIN\\Administrators, the elevated token's default owner)"
        } else {
            ""
        },
        context()
    );
}

// ----------------------------------------------------------------------------- fix note §6 test 3

/// C-47 (fix note 0005 §3 R2; §6 test 3). Guard. On a handle opened with FILE_MAP_READ only (no READ_CONTROL), the
/// owner check cannot read the owner and must not report a match: it fails closed.
#[test]
fn c47_owner_check_fails_closed_without_read_control() {
    let b = TestBroker::start();
    let (_tip, name, _size) = learned_layer(&b);
    let h = open(&name, SECTION_MAP_READ).unwrap_or_else(|e| {
        panic!(
            "guard precondition (C-47): the section {name} opens with FILE_MAP_READ; Win32 {}; {}",
            describe_win32(e),
            context()
        )
    });
    let r = rpy_core::win::section_owner_matches_self(h.0);
    assert!(
        !matches!(r, Ok(true)),
        "C-47 (fix note 0005 R2): the owner check on a handle without READ_CONTROL fails closed (Err or \
         Ok(false)), got {:?}; {}",
        r.map_err(|e| e.id()),
        context()
    );
}

// ----------------------------------------------------------------------------- fix note §6 test 4

/// C-47 (fix note 0005 §3 R3; §6 test 4; extends the locked `c47_section_is_read_only`). Guard. Opening the
/// published section with any right beyond map-read and READ_CONTROL is refused with ERROR_ACCESS_DENIED: write,
/// extend, WRITE_DAC, WRITE_OWNER and DELETE (fix note §6). `mapping_writable` stays false.
///
/// SECTION_QUERY and SECTION_MAP_EXECUTE are deliberately not in the list (re-baseline 2026-12-28). In kernel32,
/// `OpenFileMappingW` treats a desired access of exactly 0x1 as FILE_MAP_COPY and turns it into a request for
/// SECTION_MAP_READ, so passing SECTION_QUERY (also 0x1) asked for map-read, which the DACL grants: the first
/// baseline failed on a granted "SECTION_QUERY" that was never requested from the kernel (CI on de6dc20). The
/// execute bits are mapped specially by kernel32 too (FILE_MAP_EXECUTE), so 0x8 is not reliably a raw
/// SECTION_MAP_EXECUTE request either. Neither right is required by fix note §6, so both are dropped rather than
/// tested through a remapping this suite would have to rely on.
#[test]
fn c47_section_denies_write_and_security_changes() {
    let b = TestBroker::start();
    let (_tip, name, _size) = learned_layer(&b);
    assert_section_exists(&name);
    let mut failures = Vec::new();
    for (what, access) in [
        ("FILE_MAP_WRITE (SECTION_MAP_WRITE)", SECTION_MAP_WRITE),
        ("FILE_MAP_READ | FILE_MAP_WRITE", SECTION_MAP_READ | SECTION_MAP_WRITE),
        ("SECTION_EXTEND_SIZE", SECTION_EXTEND_SIZE),
        ("WRITE_DAC", WRITE_DAC),
        ("WRITE_OWNER", WRITE_OWNER),
        ("DELETE", DELETE),
    ] {
        match open(&name, access) {
            Ok(_) => failures.push(format!("{what} ({access:#x}) was granted")),
            Err(ERROR_ACCESS_DENIED) => {}
            Err(e) => failures.push(format!(
                "{what} ({access:#x}) failed with Win32 {}, not ERROR_ACCESS_DENIED",
                describe_win32(e)
            )),
        }
    }
    if mapping_writable(&name) {
        failures.push("mapping_writable is true".to_string());
    }
    assert!(
        failures.is_empty(),
        "C-47 (fix note 0005 R3): the section is read-only and owner-only to clients, and only READ_CONTROL is \
         added: {}; {}",
        failures.join("; "),
        context()
    );
}

// ----------------------------------------------------------------------------- fix note §6 test 5

/// C-47, C-48 (fix note 0005 §3 R4; §6 test 5). Guard. A Low-integrity process of the same user gets no access to
/// the published section: `rpy-acc-helper section <name>` tries FILE_MAP_READ, READ_CONTROL and both, and exits 0
/// only if all three are refused with ERROR_ACCESS_DENIED. Its exit code is three base-4 digits, one per attempt
/// (0 denied, 1 opened, 2 not found, 3 other error); 64 is a usage error.
#[test]
fn c47_low_integrity_cannot_open_section() {
    let b = TestBroker::start();
    let (_tip, name, _size) = learned_layer(&b);
    assert_section_exists(&name);
    let helper = PathBuf::from(env!("CARGO_BIN_EXE_rpy-acc-helper"));
    let code = spawn_low_integrity(&helper, &["section", &name]).wait(15 * SEC);
    let decode = |c: u32| -> String {
        if c >= 64 {
            return format!("exit {c}: usage error or helper crash");
        }
        let names = ["FILE_MAP_READ", "READ_CONTROL", "FILE_MAP_READ | READ_CONTROL"];
        let results = [
            "denied",
            "OPENED",
            "not found (the name is not visible: inconclusive)",
            "other error",
        ];
        (0..3)
            .map(|i| format!("{}: {}", names[i], results[((c >> (2 * i)) & 3) as usize]))
            .collect::<Vec<_>>()
            .join(", ")
    };
    assert_eq!(
        code,
        Some(0),
        "C-47 (fix note 0005 R4): a Low-integrity process of the same user is refused every access to {name}: {}; \
         {}",
        code.map(decode).unwrap_or_else(|| "the helper timed out".into()),
        context()
    );
}

// ----------------------------------------------------------------------------- fix note §6 test 6

/// C-47 (fix note 0005 §3 R2; §6 test 6). Guard. The shared owner check returns `Ok(false)` for a `Local\rpy-…`
/// section that grants the user map-read and READ_CONTROL but is owned by BUILTIN\Administrators. A control section
/// with the same DACL, owned by the user, first shows the check can return `Ok(true)`, so the `Ok(false)` is about
/// the owner. Making Administrators the owner needs an elevated test process; otherwise the test reports
/// INCONCLUSIVE and fails.
#[test]
fn c47_owner_check_rejects_foreign_owner() {
    let user = user_sid();
    let dacl = user_read_dacl();
    let bytes = [0u8; 64];

    let (_own, own_name) = create_section(&format!("O:{user}{dacl}"), &bytes).unwrap_or_else(|(step, e)| {
        panic!(
            "setup: user-owned control section: {step} failed, Win32 {e}; {}",
            context()
        )
    });
    let own = open(&own_name, SECTION_MAP_READ | READ_CONTROL).unwrap_or_else(|e| {
        panic!(
            "control: the user-owned section opens with FILE_MAP_READ | READ_CONTROL; Win32 {}; {}",
            describe_win32(e),
            context()
        )
    });
    assert_eq!(
        owner_of(&own).as_deref(),
        Ok(user.as_str()),
        "control: the section is owned by the user"
    );
    let r = rpy_core::win::section_owner_matches_self(own.0);
    assert!(
        matches!(r, Ok(true)),
        "control (C-47): the owner check accepts a user-owned section opened with READ_CONTROL, got {:?}; {}",
        r.map_err(|e| e.id()),
        context()
    );

    assert!(
        is_elevated(),
        "C-47 (fix note 0005 R2): INCONCLUSIVE: the test process is not elevated, so it cannot make \
         BUILTIN\\Administrators the owner of a section; run the suite elevated (CI does). {}",
        context()
    );
    let (_foreign, foreign_name) = create_section(&format!("O:BA{dacl}"), &bytes).unwrap_or_else(|(step, e)| {
        panic!(
            "C-47 (fix note 0005 R2): INCONCLUSIVE: an Administrators-owned section could not be made: {step} \
             failed, Win32 {e}; {}",
            context()
        )
    });
    let foreign = open(&foreign_name, SECTION_MAP_READ | READ_CONTROL).unwrap_or_else(|e| {
        panic!(
            "guard precondition: the Administrators-owned section opens with FILE_MAP_READ | READ_CONTROL; Win32 \
             {}; {}",
            describe_win32(e),
            context()
        )
    });
    assert_eq!(
        owner_of(&foreign).as_deref(),
        Ok(SID_ADMINISTRATORS),
        "guard precondition: the section is owned by BUILTIN\\Administrators"
    );
    let r = rpy_core::win::section_owner_matches_self(foreign.0);
    assert!(
        matches!(r, Ok(false)),
        "C-47 (fix note 0005 R2): the owner check rejects a section owned by BUILTIN\\Administrators with \
         Ok(false), got {:?}; {}",
        r.map_err(|e| e.id()),
        context()
    );
}

// ----------------------------------------------------------------------------- the seam DLL (fix note §6 test 2)

type ReadUserLayer = unsafe extern "system" fn(*const u16, u64, *mut u8, usize, *mut usize) -> i32;

/// `RPY_SEAM_DLL`: the seam DLL (fix note §6 test 2). Fails clearly when unset or missing, or when it is the
/// release DLL.
fn seam_dll() -> PathBuf {
    let raw = std::env::var_os("RPY_SEAM_DLL").unwrap_or_else(|| {
        panic!(
            "C-47 (fix note 0005 §6 test 2): RPY_SEAM_DLL is not set. Build the seam DLL with \
             `cargo build -p rpy-tip --release --features test-seam --target-dir target/seam` and set RPY_SEAM_DLL \
             to target/seam/release/rpy_tip.dll"
        )
    });
    let p = std::path::absolute(PathBuf::from(raw)).expect("absolute RPY_SEAM_DLL");
    assert!(
        p.is_file(),
        "C-47 (fix note 0005 §6 test 2): RPY_SEAM_DLL = {} is not a file; the seam DLL was not built",
        p.display()
    );
    let canon = |q: &Path| std::fs::canonicalize(q).ok();
    assert!(
        canon(&p) != canon(&bin_path("rpy_tip.dll")),
        "C-47: RPY_SEAM_DLL must be the seam build (target/seam), not the release DLL in RPY_BIN_DIR"
    );
    p
}

/// The seam export, from the seam DLL loaded once for this process and never freed (no window or COM object is
/// involved, but nothing is gained by unloading it). Fails clearly when the export is absent.
fn seam() -> ReadUserLayer {
    static SEAM: OnceLock<usize> = OnceLock::new();
    let f = *SEAM.get_or_init(|| {
        let path = seam_dll();
        // SAFETY: loads the seam build of rpy_tip.dll; it stays loaded for the rest of the process.
        let h = unsafe { LoadLibraryW(&HSTRING::from(path.as_os_str())) }
            .unwrap_or_else(|e| panic!("LoadLibraryW({}): {e}", path.display()));
        let c = std::ffi::CString::new(SEAM_READ_USER_LAYER).unwrap();
        // SAFETY: `h` is the module loaded above.
        let p = unsafe { GetProcAddress(h, PCSTR(c.as_ptr() as *const u8)) }.unwrap_or_else(|| {
            panic!(
                "seam missing (fix note 0005 §6 test 2): {} does not export {SEAM_READ_USER_LAYER}. Build rpy-tip \
                 with `--features test-seam`; the export is pinned in the docs of tests/acceptance/tests/\
                 broker_c47_read.rs as `extern \"system\" fn {SEAM_READ_USER_LAYER}(name: *const u16, size: u64, \
                 out: *mut u8, out_cap: usize, out_len: *mut usize) -> i32`",
                path.display()
            )
        });
        p as usize
    });
    // SAFETY: the export has the pinned signature (module docs).
    unsafe { std::mem::transmute::<usize, ReadUserLayer>(f) }
}

/// Calls the seam on `(name, size)` with a buffer of exactly `size` bytes: the return value and the bytes written.
fn seam_read(name: &str, size: u64) -> (i32, Vec<u8>) {
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let mut out = vec![0u8; size as usize];
    let mut len = usize::MAX;
    // SAFETY: the pointers are valid for the call; `out` has `size` bytes.
    let rc = unsafe { (seam())(wide.as_ptr(), size, out.as_mut_ptr(), out.len(), &mut len) };
    if rc == 0 {
        assert_eq!(len as u64, size, "seam contract: on success *out_len is exactly size");
    } else {
        assert_eq!(len, 0, "seam contract: on failure (return {rc:#x}) *out_len is 0");
    }
    out.truncate(if rc == 0 { len } else { 0 });
    (rc, out)
}

fn seam_result(rc: i32) -> String {
    match rc {
        0 => "0 (ok)".into(),
        1..=99 => format!("{rc} (E-{rc:02})"),
        E_INVALIDARG => "E_INVALIDARG".into(),
        other => format!("{other:#x}"),
    }
}

/// C-47, INV-07, R-04 (fix note 0005 §3 R1, R2, R5; §6 test 2, D-2 option B). The TIP's own read sequence, through
/// the seam: the section the broker published after a Learn is opened, owner-checked, mapped, copied and decoded
/// by the function `BrokerLink::user_layer` uses, the seam returns 0, and the bytes hold the learned word.
/// Red before the fix: the seam returns 3 (E-03), because the owner check on a FILE_MAP_READ-only handle fails.
#[test]
#[ignore = "CI: needs RPY_SEAM_DLL (rpy-tip built with --features test-seam); run with --ignored"]
fn c47_tip_reads_published_user_layer() {
    let b = TestBroker::start();
    let (_tip, name, size) = learned_layer(&b);
    assert_section_exists(&name);
    let (rc, bytes) = seam_read(&name, size);
    assert_eq!(
        rc,
        0,
        "C-47 (fix note 0005 R1, R2, R5): the TIP's read of the published section {name} succeeds; the seam \
         returned {}. Diagnosis from the test process: {}",
        seam_result(rc),
        diagnose(&name)
    );
    assert!(
        texts_in(bytes, "seam read").contains(&WORD.to_string()),
        "C-47, INV-07: the layer the TIP read holds the learned {WORD}"
    );
}

/// C-47 (fix note 0005 §3 R5, R1; §6 test 2). The TIP asks for no more than map-read plus READ_CONTROL: a
/// `Local\rpy-…` section owned by the user whose DACL grants the user exactly FILE_MAP_READ | READ_CONTROL, holding
/// a valid user layer, is read by the seam with 0 and the same bytes. A TIP that asked for any other right (for
/// example SECTION_QUERY or GENERIC_READ) would be refused at the open. Red before the fix: E-03 from the owner
/// check (the TIP's handle has no READ_CONTROL).
#[test]
#[ignore = "CI: needs RPY_SEAM_DLL (rpy-tip built with --features test-seam); run with --ignored"]
fn c47_tip_read_needs_only_map_read_and_read_control() {
    let b = TestBroker::start();
    let bytes = learned_layer_bytes(&b);
    let user = user_sid();
    let (_h, name) = create_section(&format!("O:{user}{}", user_read_dacl()), &bytes)
        .unwrap_or_else(|(step, e)| panic!("setup: user-owned section: {step} failed, Win32 {e}; {}", context()));
    assert_section_exists(&name);
    let (rc, got) = seam_read(&name, bytes.len() as u64);
    assert_eq!(
        rc,
        0,
        "C-47 (fix note 0005 R5): the TIP reads a user-owned section that grants exactly FILE_MAP_READ | \
         READ_CONTROL; the seam returned {}. Diagnosis from the test process: {}",
        seam_result(rc),
        diagnose(&name)
    );
    assert_eq!(got, bytes, "C-47: the TIP read the bytes the section holds");
}

/// C-47 (fix note 0005 §3 R2; §6 test 6, seam part). Guard. The TIP's read of a `Local\rpy-…` section owned by
/// BUILTIN\Administrators, with the same DACL and content as in `c47_tip_read_needs_only_map_read_and_read_control`,
/// returns 3 (E-03) and no bytes: the owner check stays and fails closed. Before the fix it also returns E-03, for
/// a different reason (no READ_CONTROL); the paired test above is what shows the owner is the deciding difference
/// after the fix. Needs an elevated test process; otherwise INCONCLUSIVE and failed.
#[test]
#[ignore = "CI: needs RPY_SEAM_DLL (rpy-tip built with --features test-seam); run with --ignored"]
fn c47_tip_read_rejects_foreign_owner() {
    let b = TestBroker::start();
    let bytes = learned_layer_bytes(&b);
    assert!(
        is_elevated(),
        "C-47 (fix note 0005 R2): INCONCLUSIVE: the test process is not elevated, so it cannot make \
         BUILTIN\\Administrators the owner of a section; run elevated (CI does). {}",
        context()
    );
    let (_h, name) = create_section(&format!("O:BA{}", user_read_dacl()), &bytes).unwrap_or_else(|(step, e)| {
        panic!(
            "C-47 (fix note 0005 R2): INCONCLUSIVE: an Administrators-owned section could not be made: {step} \
             failed, Win32 {e}; {}",
            context()
        )
    });
    let h = open(&name, SECTION_MAP_READ | READ_CONTROL).unwrap_or_else(|e| {
        panic!(
            "guard precondition: the Administrators-owned section opens with FILE_MAP_READ | READ_CONTROL; Win32 \
             {}; {}",
            describe_win32(e),
            context()
        )
    });
    assert_eq!(
        owner_of(&h).as_deref(),
        Ok(SID_ADMINISTRATORS),
        "guard precondition: the section is owned by BUILTIN\\Administrators"
    );
    let (rc, got) = seam_read(&name, bytes.len() as u64);
    assert_eq!(
        rc,
        3,
        "C-47 (fix note 0005 R2): the TIP refuses a section owned by BUILTIN\\Administrators with E-03; the seam \
         returned {}; {}",
        seam_result(rc),
        context()
    );
    assert!(
        got.is_empty(),
        "C-47 (fix note 0005 R2): no layer bytes from a refused section"
    );
}
