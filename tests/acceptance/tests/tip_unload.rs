//! Acceptance tests: unload safety of `rpy_tip.dll`, and the candidate window after the DLL is unloaded and
//! loaded again in the same process. Fix path "candidate window after a DLL reload" (fix_note.md §4, §6
//! tests 1-4). Covers C-71, C-68 and A.6. Windows-only. Written by the Reviewer (Fix path step 2); locked.
//!
//! - `c71_c68_candidate_window_after_dll_reload` and `c68_dllcanunloadnow_false_while_a_window_exists` load
//!   the seam DLL named by `RPY_SEAM_DLL`. They are ignored by default, like the CI-only C-85 MSI test; CI runs
//!   them with `--ignored`. When run, a missing variable or a missing file fails them with a clear message.
//! - `c68_dllcanunloadnow_counts_factory_and_locks` and `a6_release_dll_has_no_test_seam` use the release DLL
//!   from `RPY_BIN_DIR` (default `target/release`), as `tip.rs` does. They run in the default suite.
//!
//! The seam, pinned by fix_note.md §6. It exists only in a DLL built with the `rpy-tip` cargo feature
//! `test-seam` (`cargo build -p rpy-tip --release --features test-seam --target-dir target/seam`):
//!
//! ```text
//! extern "system" fn RpyTestShowCandidateWindow() -> isize
//!     On the calling thread, with no owner window, shows a candidate window for a fixed non-empty model
//!     (two candidates, highlight 0) through `CandidateWindow::show`. Returns the window handle, or 0 when the
//!     window could not be created or drawn (the E-25 path). The window lives until the second export
//!     destroys it.
//! extern "system" fn RpyTestDestroyCandidateWindow(hwnd: isize) -> i32
//!     Destroys a window returned by the first export through the same path as deactivation. Returns 0 (S_OK),
//!     or a failing HRESULT for an unknown handle.
//! ```
//!
//! Safety rule: a test never frees a DLL while a window of the candidate-window class exists on the test
//! thread, or while the DLL says COM objects are still alive; that would leave unmapped code reachable in the
//! test process. In those cases the DLL is leaked and the test fails.
#![cfg(windows)]

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use rpy_acceptance::bin_path;
use rpy_tip::CLSID_TEXT_SERVICE;
use windows::Win32::Foundation::{FreeLibrary, HINSTANCE, HMODULE, HWND, LPARAM};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumThreadWindows, EnumWindows, GWLP_WNDPROC, GetClassInfoExW, GetClassNameW, GetWindowLongPtrW,
    GetWindowThreadProcessId, WNDCLASSEXW,
};
use windows::core::{BOOL, GUID, HSTRING, PCSTR};

/// The candidate window's class (fix_note.md §1, §6).
const WINDOW_CLASS: &str = "RustPinyin.CandidateWindow";
/// The seam exports (fix_note.md §6).
const SEAM_SHOW: &str = "RpyTestShowCandidateWindow";
const SEAM_DESTROY: &str = "RpyTestDestroyCandidateWindow";
/// The user-layer read seam (fix note 0005 §6 test 2), pinned in `broker_c47_read.rs`. Listed here only so the A.6
/// check below covers it.
const SEAM_READ_USER_LAYER: &str = "RpyTestReadUserLayer";

const S_OK: i32 = 0;
const S_FALSE: i32 = 1;

const IID_IUNKNOWN: GUID = GUID::from_u128(0x00000000_0000_0000_C000_000000000046);
const IID_ICLASSFACTORY: GUID = GUID::from_u128(0x00000001_0000_0000_C000_000000000046);

/// The two seam tests load and free the same file and count windows of one class in this process, so they must
/// not overlap.
static SEAM_SERIAL: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    SEAM_SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

// ----------------------------------------------------------------------------- windows of the class

fn class_name(h: HWND) -> String {
    let mut buf = [0u16; 256];
    let n = unsafe { GetClassNameW(h, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

unsafe extern "system" fn collect(h: HWND, l: LPARAM) -> BOOL {
    // SAFETY: `l` is the `Vec<HWND>` passed by the caller below, alive for the enumeration.
    unsafe { (*(l.0 as *mut Vec<HWND>)).push(h) };
    BOOL(1)
}

/// Windows of the candidate-window class owned by the calling thread.
fn class_windows_on_thread() -> Vec<isize> {
    let mut all: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumThreadWindows(
            GetCurrentThreadId(),
            Some(collect),
            LPARAM(&mut all as *mut Vec<HWND> as isize),
        );
    }
    all.into_iter()
        .filter(|h| class_name(*h) == WINDOW_CLASS)
        .map(|h| h.0 as isize)
        .collect()
}

/// Top-level windows of the candidate-window class owned by this process (any thread).
fn class_windows_in_process() -> Vec<isize> {
    let mut all: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut all as *mut Vec<HWND> as isize));
    }
    let me = std::process::id();
    all.into_iter()
        .filter(|h| {
            let mut pid = 0u32;
            unsafe { GetWindowThreadProcessId(*h, Some(&mut pid)) };
            pid == me && class_name(*h) == WINDOW_CLASS
        })
        .map(|h| h.0 as isize)
        .collect()
}

/// True when the class is registered for the module handle `base` (an application-local class).
fn class_registered_for(base: usize) -> bool {
    let mut wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        ..Default::default()
    };
    unsafe {
        GetClassInfoExW(
            Some(HINSTANCE(base as *mut c_void)),
            &HSTRING::from(WINDOW_CLASS),
            &mut wc,
        )
    }
    .is_ok()
}

fn is_loaded(path: &Path) -> bool {
    unsafe { GetModuleHandleW(&HSTRING::from(path.as_os_str())) }.is_ok()
}

// ----------------------------------------------------------------------------- a loaded DLL

struct Module {
    h: HMODULE,
    path: PathBuf,
}

impl Module {
    fn load(path: &Path) -> Module {
        let h = unsafe { LoadLibraryW(&HSTRING::from(path.as_os_str())) }
            .unwrap_or_else(|e| panic!("LoadLibraryW({}): {e}", path.display()));
        Module {
            h,
            path: path.to_path_buf(),
        }
    }

    fn base(&self) -> usize {
        self.h.0 as usize
    }

    /// The address range of the mapped image (base .. base + SizeOfImage).
    fn image_range(&self) -> std::ops::Range<usize> {
        let base = self.base();
        // SAFETY: `base` is a module mapped by the loader; its DOS and NT headers are readable.
        let size = unsafe {
            let p = base as *const u8;
            let pe = std::ptr::read_unaligned(p.add(0x3C) as *const u32) as usize;
            // NT signature (4) + file header (20) + SizeOfImage at offset 56 of the optional header.
            std::ptr::read_unaligned(p.add(pe + 24 + 56) as *const u32) as usize
        };
        base..base + size
    }

    fn proc(&self, name: &str) -> Option<unsafe extern "system" fn() -> isize> {
        let c = std::ffi::CString::new(name).unwrap();
        unsafe { GetProcAddress(self.h, PCSTR(c.as_ptr() as *const u8)) }
    }

    fn can_unload_now(&self) -> i32 {
        let f = self
            .proc("DllCanUnloadNow")
            .unwrap_or_else(|| panic!("A.6: {} exports DllCanUnloadNow", self.path.display()));
        let f: unsafe extern "system" fn() -> i32 = unsafe { std::mem::transmute(f) };
        unsafe { f() }
    }

    /// The text service's class factory, from `DllGetClassObject(CLSID_TEXT_SERVICE, IID_IClassFactory)`.
    fn class_factory(&self) -> Com {
        let f = self
            .proc("DllGetClassObject")
            .unwrap_or_else(|| panic!("A.6: {} exports DllGetClassObject", self.path.display()));
        let f: unsafe extern "system" fn(*const GUID, *const GUID, *mut *mut c_void) -> i32 =
            unsafe { std::mem::transmute(f) };
        let mut out: *mut c_void = std::ptr::null_mut();
        let hr = unsafe { f(&CLSID_TEXT_SERVICE, &IID_ICLASSFACTORY, &mut out) };
        assert!(
            hr == S_OK && !out.is_null(),
            "C-55: DllGetClassObject(CLSID_TEXT_SERVICE, IID_IClassFactory) succeeds, got {hr:#x}"
        );
        Com(out)
    }

    /// Keeps the DLL mapped for the rest of the process (used when freeing it would be unsafe).
    fn leak(self) {
        std::mem::forget(self);
    }
}

impl Drop for Module {
    fn drop(&mut self) {
        // Never unmap the DLL under a live window of its class: leak it instead.
        if class_windows_on_thread().is_empty() {
            unsafe {
                let _ = FreeLibrary(self.h);
            }
        } else {
            eprintln!(
                "{} left loaded: a window of class {WINDOW_CLASS} still exists on the test thread",
                self.path.display()
            );
        }
    }
}

// ----------------------------------------------------------------------------- COM objects, by hand

#[repr(C)]
#[allow(dead_code)] // the full vtable layout; only `release` is called
struct UnknownVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}

#[repr(C)]
struct ClassFactoryVtbl {
    base: UnknownVtbl,
    create_instance: unsafe extern "system" fn(*mut c_void, *mut c_void, *const GUID, *mut *mut c_void) -> i32,
    lock_server: unsafe extern "system" fn(*mut c_void, BOOL) -> i32,
}

/// One owned COM reference; released on drop (always before the `Module` that made it, by declaration order).
struct Com(*mut c_void);

impl Com {
    fn factory_vtbl(&self) -> &ClassFactoryVtbl {
        // SAFETY: only used on pointers obtained as IClassFactory.
        unsafe { &**(self.0 as *const *const ClassFactoryVtbl) }
    }

    fn lock_server(&self, lock: bool) -> i32 {
        unsafe { (self.factory_vtbl().lock_server)(self.0, BOOL(lock as i32)) }
    }

    fn create_instance(&self) -> Com {
        let mut out: *mut c_void = std::ptr::null_mut();
        let hr =
            unsafe { (self.factory_vtbl().create_instance)(self.0, std::ptr::null_mut(), &IID_IUNKNOWN, &mut out) };
        assert!(
            hr == S_OK && !out.is_null(),
            "C-55: IClassFactory::CreateInstance(IID_IUnknown) succeeds, got {hr:#x}"
        );
        Com(out)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: every COM interface starts with the IUnknown vtable; `self.0` is an owned reference.
        unsafe {
            let vtbl = &**(self.0 as *const *const UnknownVtbl);
            (vtbl.release)(self.0);
        }
    }
}

// ----------------------------------------------------------------------------- the seam DLL

/// `RPY_SEAM_DLL`: the seam DLL (fix_note.md §6). Fails clearly when unset or missing.
fn seam_dll() -> PathBuf {
    let raw = std::env::var_os("RPY_SEAM_DLL").unwrap_or_else(|| {
        panic!(
            "C-71/C-68: RPY_SEAM_DLL is not set. Build the seam DLL with \
             `cargo build -p rpy-tip --release --features test-seam --target-dir target/seam` and set RPY_SEAM_DLL \
             to target/seam/release/rpy_tip.dll (fix_note.md §6)"
        )
    });
    let p = std::path::absolute(PathBuf::from(raw)).expect("absolute RPY_SEAM_DLL");
    assert!(
        p.is_file(),
        "C-71/C-68: RPY_SEAM_DLL = {} is not a file; the seam DLL was not built (fix_note.md §6)",
        p.display()
    );
    let canon = |q: &Path| std::fs::canonicalize(q).ok();
    assert!(
        canon(&p) != canon(&bin_path("rpy_tip.dll")),
        "C-71/C-68: RPY_SEAM_DLL must be the seam build (target/seam), not the release DLL in RPY_BIN_DIR"
    );
    p
}

struct Seam {
    m: Module,
    show: unsafe extern "system" fn() -> isize,
    destroy: unsafe extern "system" fn(isize) -> i32,
}

impl Seam {
    fn load(path: &Path) -> Seam {
        let m = Module::load(path);
        let missing = |name: &str| -> ! {
            panic!(
                "seam missing: {} does not export {name}. Build rpy-tip with `--features test-seam` \
                 (fix_note.md §6 pins RpyTestShowCandidateWindow() -> isize and \
                 RpyTestDestroyCandidateWindow(hwnd: isize) -> i32)",
                path.display()
            )
        };
        let show = m.proc(SEAM_SHOW).unwrap_or_else(|| missing(SEAM_SHOW));
        let destroy = m.proc(SEAM_DESTROY).unwrap_or_else(|| missing(SEAM_DESTROY));
        let destroy: unsafe extern "system" fn(isize) -> i32 = unsafe { std::mem::transmute(destroy) };
        Seam { m, show, destroy }
    }

    fn base(&self) -> usize {
        self.m.base()
    }

    fn show(&self) -> isize {
        unsafe { (self.show)() }
    }

    fn destroy(&self, hwnd: isize) -> i32 {
        unsafe { (self.destroy)(hwnd) }
    }

    fn can_unload_now(&self) -> i32 {
        self.m.can_unload_now()
    }
}

fn verdict(failures: &[String]) {
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

// ----------------------------------------------------------------------------- fix_note.md §6 test 1

/// C-71, C-68 (fix_note.md §4 items 1 and 2). After the DLL is unloaded, no window class of it stays
/// registered; after it is loaded again at the same base address, the candidate window is created, and its
/// window procedure lies in the image loaded now.
#[test]
#[ignore = "CI: needs RPY_SEAM_DLL (rpy-tip built with --features test-seam); run with --ignored"]
fn c71_c68_candidate_window_after_dll_reload() {
    let _serial = serial();
    let path = seam_dll();
    let mut failures: Vec<String> = Vec::new();

    let first = Seam::load(&path);
    let base = first.base();
    let h = first.show();
    assert_ne!(
        h, 0,
        "C-71: RpyTestShowCandidateWindow shows a window (returned 0, the E-25 path). If another test in this \
         process already loaded and freed the seam DLL, this load is itself a reload (fix_note.md §3.2)"
    );
    assert_eq!(
        first.destroy(h),
        S_OK,
        "seam: RpyTestDestroyCandidateWindow destroys the window it returned"
    );
    let hr = first.can_unload_now();
    if hr != S_OK {
        first.m.leak();
        panic!("C-68: DllCanUnloadNow returns S_OK once the only window is destroyed, got {hr:#x}");
    }
    drop(first);
    assert!(
        !is_loaded(&path),
        "C-68 (setup): the seam DLL is unloaded after FreeLibrary; something still holds a reference to it"
    );

    if class_registered_for(base) {
        failures.push(format!(
            "C-68 (fix_note.md §4 item 2): after the DLL is unloaded, window class {WINDOW_CLASS} is still \
             registered for its old module handle {base:#x}, with a window procedure in the unloaded image"
        ));
    }

    // Only a reload at the same base reproduces fix_note.md §3.2; a different base would register a new class.
    let mut again = None;
    for _ in 0..10 {
        let m = Seam::load(&path);
        if m.base() == base {
            again = Some(m);
            break;
        }
        drop(m); // nothing was shown through this load, so freeing it is safe
    }
    let again = again.unwrap_or_else(|| {
        panic!(
            "C-71: inconclusive: the reload never mapped at the same base {base:#x}, and only the same-base \
             reload reproduces fix_note.md §3.2. Failures so far: {failures:?}"
        )
    });

    let h2 = again.show();
    if h2 == 0 {
        failures.push(
            "C-71 (fix_note.md §4 item 1): after the DLL is unloaded and loaded again at the same base, \
             RpyTestShowCandidateWindow returns 0: the candidate window cannot be created (E-25 path)"
                .to_string(),
        );
    } else {
        let proc = unsafe { GetWindowLongPtrW(HWND(h2 as *mut c_void), GWLP_WNDPROC) } as usize;
        let image = again.m.image_range();
        if !image.contains(&proc) {
            failures.push(format!(
                "C-71 (fix_note.md §4 item 1): the window procedure {proc:#x} lies outside the image loaded \
                 now ({:#x}..{:#x})",
                image.start, image.end
            ));
        }
        assert_eq!(
            again.destroy(h2),
            S_OK,
            "seam: RpyTestDestroyCandidateWindow destroys the window it returned"
        );
    }
    let hr = again.can_unload_now();
    if hr != S_OK {
        failures.push(format!(
            "C-68: DllCanUnloadNow returns S_OK after the reload once no window exists, got {hr:#x}"
        ));
        again.m.leak();
    } else {
        drop(again);
    }
    verdict(&failures);
}

// ----------------------------------------------------------------------------- fix_note.md §6 test 2

/// C-68 (fix_note.md §4 items 2 and 3). `DllCanUnloadNow` returns S_FALSE while a candidate window of the DLL
/// exists and S_OK once it is destroyed; after the DLL is freed, no window of its class exists.
#[test]
#[ignore = "CI: needs RPY_SEAM_DLL (rpy-tip built with --features test-seam); run with --ignored"]
fn c68_dllcanunloadnow_false_while_a_window_exists() {
    let _serial = serial();
    let path = seam_dll();
    let mut failures: Vec<String> = Vec::new();

    let seam = Seam::load(&path);
    let h = seam.show();
    assert_ne!(
        h, 0,
        "C-71: RpyTestShowCandidateWindow shows a window (returned 0, the E-25 path). If another test in this \
         process already loaded and freed the seam DLL, this load is itself a reload (fix_note.md §3.2)"
    );
    let hr = seam.can_unload_now();
    if hr != S_FALSE {
        failures.push(format!(
            "C-68 (fix_note.md §4 item 3): DllCanUnloadNow returns S_FALSE (1) while a candidate window of the \
             DLL exists, got {hr:#x}; S_OK lets COM free the DLL under a live window"
        ));
    }
    assert_eq!(
        seam.destroy(h),
        S_OK,
        "seam: RpyTestDestroyCandidateWindow destroys the window it returned"
    );
    let twice = seam.destroy(h);
    if twice >= 0 {
        failures.push(format!(
            "seam (fix_note.md §6): RpyTestDestroyCandidateWindow returns a failing HRESULT for an unknown \
             handle, got {twice:#x}"
        ));
    }
    let hr = seam.can_unload_now();
    if hr != S_OK {
        failures.push(format!(
            "C-68 (fix_note.md §4 item 3): DllCanUnloadNow returns S_OK once the window is destroyed, got {hr:#x}"
        ));
        seam.m.leak();
        verdict(&failures);
        return;
    }
    let before_free = class_windows_on_thread();
    assert!(
        before_free.is_empty(),
        "C-68: no window of class {WINDOW_CLASS} is left on the thread after the seam destroyed it: {before_free:?}"
    );
    drop(seam);
    let on_thread = class_windows_on_thread();
    if !on_thread.is_empty() {
        failures.push(format!(
            "C-68 (fix_note.md §4 item 2): windows of class {WINDOW_CLASS} remain on the test thread after \
             FreeLibrary: {on_thread:?}"
        ));
    }
    let in_process = class_windows_in_process();
    if !in_process.is_empty() {
        failures.push(format!(
            "C-68 (fix_note.md §4 item 2): windows of class {WINDOW_CLASS} remain in the test process after \
             FreeLibrary: {in_process:?}"
        ));
    }
    verdict(&failures);
}

// ----------------------------------------------------------------------------- fix_note.md §6 test 3

/// C-68 (fix_note.md §4 item 3). `DllCanUnloadNow` counts a held class factory and a server lock taken through
/// `IClassFactory::LockServer`, as well as a live text service.
#[test]
fn c68_dllcanunloadnow_counts_factory_and_locks() {
    let dll = Module::load(&bin_path("rpy_tip.dll"));
    let mut failures: Vec<String> = Vec::new();
    let expect = |failures: &mut Vec<String>, want: i32, what: &str| {
        let got = dll.can_unload_now();
        if got != want {
            failures.push(format!(
                "C-68 (fix_note.md §4 item 3): DllCanUnloadNow {what}: expected {want:#x}, got {got:#x}"
            ));
        }
    };

    expect(&mut failures, S_OK, "with nothing held (precondition)");
    {
        let _factory = dll.class_factory();
        expect(&mut failures, S_FALSE, "while the class factory is held");
    }
    expect(&mut failures, S_OK, "after the class factory is released");

    {
        let factory = dll.class_factory();
        assert_eq!(factory.lock_server(true), S_OK, "C-55: LockServer(TRUE) succeeds");
    }
    expect(
        &mut failures,
        S_FALSE,
        "while the server is locked through LockServer(TRUE) and no factory is held",
    );
    {
        let factory = dll.class_factory();
        assert_eq!(factory.lock_server(false), S_OK, "C-55: LockServer(FALSE) succeeds");
    }
    expect(
        &mut failures,
        S_OK,
        "after LockServer(FALSE) and the factory are released",
    );

    {
        let service = {
            let factory = dll.class_factory();
            factory.create_instance()
        };
        expect(&mut failures, S_FALSE, "while a text service is held (guard)");
        drop(service);
    }
    expect(&mut failures, S_OK, "after the text service is released");
    verdict(&failures);
}

// ----------------------------------------------------------------------------- fix_note.md §6 test 4

/// Names in a PE file's export directory.
fn pe_export_names(path: &Path) -> Vec<String> {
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
    let dd = opt + if u16_at(opt) == 0x20B { 112 } else { 96 };
    let sections: Vec<(usize, usize, usize)> = (0..nsec)
        .map(|i| {
            let s = opt + opt_size + i * 40;
            (u32_at(s + 12), u32_at(s + 8).max(u32_at(s + 16)), u32_at(s + 20))
        })
        .collect();
    let file_off = |r: usize| -> usize {
        sections
            .iter()
            .find(|(va, sz, _)| r >= *va && r < va + sz)
            .map(|(va, _, raw)| r - va + raw)
            .unwrap_or_else(|| panic!("RVA {r:#x} outside every section of {}", path.display()))
    };
    let exp = u32_at(dd);
    if exp == 0 {
        return Vec::new();
    }
    let dir = file_off(exp);
    let count = u32_at(dir + 24);
    let names = file_off(u32_at(dir + 32));
    (0..count)
        .map(|i| {
            let o = file_off(u32_at(names + 4 * i));
            let end = b[o..].iter().position(|&c| c == 0).map(|n| o + n).unwrap_or(b.len());
            String::from_utf8_lossy(&b[o..end]).into_owned()
        })
        .collect()
}

/// A.6 (fix_note.md §4, §6 test 4; fix note 0005 §6 test 2). The shipped `rpy_tip.dll` does not export the test
/// seam: it exists only in a DLL built with the `test-seam` feature.
#[test]
fn a6_release_dll_has_no_test_seam() {
    let path = bin_path("rpy_tip.dll");
    let names = pe_export_names(&path);
    for seam in [SEAM_SHOW, SEAM_DESTROY, SEAM_READ_USER_LAYER] {
        assert!(
            !names.iter().any(|n| n == seam),
            "A.6: the release rpy_tip.dll ({}) does not export {seam}; the seam is built only with the \
             test-seam feature. Exports: {names:?}",
            path.display()
        );
    }
}
