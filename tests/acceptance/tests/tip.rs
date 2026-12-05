//! Acceptance tests: `rpy-tip` registration plan, DLL exports, (un)registration,
//! and process-wide side effects of loading the DLL.
//! Covers C-55, C-56, C-57, E-23, INV-15 (load). Windows-only.
//! The DLL is taken from `RPY_BIN_DIR` (default `target/release`).
#![cfg(windows)]

use std::path::Path;

use rpy_acceptance::win::*;
use rpy_acceptance::*;
use rpy_tip::{
    CLSID_TEXT_SERVICE, GUID_DISPLAY_ATTRIBUTE_INPUT, GUID_PRESERVED_KEY_SCRIPT, GUID_PROFILE, LANGID_ZH_CN,
    registration_plan,
};
use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::UI::TextServices::{
    GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER, GUID_TFCAT_TIP_KEYBOARD, GUID_TFCAT_TIPCAP_COMLESS,
    GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT, GUID_TFCAT_TIPCAP_INPUTMODECOMPARTMENT, GUID_TFCAT_TIPCAP_SECUREMODE,
    GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT, GUID_TFCAT_TIPCAP_UIELEMENTENABLED,
};
use windows::core::{GUID, HSTRING, PCSTR};

fn categories() -> Vec<GUID> {
    vec![
        GUID_TFCAT_TIP_KEYBOARD,
        GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER,
        GUID_TFCAT_TIPCAP_UIELEMENTENABLED,
        GUID_TFCAT_TIPCAP_SECUREMODE,
        GUID_TFCAT_TIPCAP_COMLESS,
        GUID_TFCAT_TIPCAP_INPUTMODECOMPARTMENT,
        GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT,
        GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
    ]
}

// ----------------------------------------------------------------------------- C-55

#[test]
fn c55_contract_constants() {
    assert_eq!(
        CLSID_TEXT_SERVICE,
        GUID::from_u128(0xB7E3A1C4_5D2F_4E86_9B0A_3C7F1D2E8A65)
    );
    assert_eq!(GUID_PROFILE, GUID::from_u128(0xE4C2F9A7_1B3D_4A58_8C6E_0F9D2B7A1C34));
    assert_eq!(
        GUID_DISPLAY_ATTRIBUTE_INPUT,
        GUID::from_u128(0x5A1D7E3C_9F42_4B0E_A6C8_2D4E7F9B1A53)
    );
    assert_eq!(
        GUID_PRESERVED_KEY_SCRIPT,
        GUID::from_u128(0xC93B5E17_2A6D_4F08_B1E4_7D85A0C3F962)
    );
    assert_eq!(LANGID_ZH_CN, 0x0804);
}

#[test]
fn c55_registration_plan() {
    let p = registration_plan();
    assert_eq!(p.clsid, CLSID_TEXT_SERVICE, "C-55: clsid");
    assert_eq!(p.profile, GUID_PROFILE, "C-55: profile");
    assert_eq!(p.langid, 0x0804, "C-55: langid");
    assert_eq!(p.description, "RustPinyin", "C-55: description");
    assert_eq!(p.threading_model, "Apartment", "C-55: threading model");
    let mut got = p.categories.clone();
    let mut want = categories();
    got.sort_by_key(|g| g.to_u128());
    want.sort_by_key(|g| g.to_u128());
    assert_eq!(got, want, "C-55: exactly these categories");
    assert_eq!(p.categories.len(), 8, "C-55: no duplicates");
}

// ----------------------------------------------------------------------------- DLL helpers

struct Dll(HMODULE);

impl Dll {
    fn load(path: &Path) -> Dll {
        let h = unsafe { LoadLibraryW(&HSTRING::from(path.as_os_str())) }.expect("LoadLibraryW(rpy_tip.dll)");
        Dll(h)
    }
    fn export(&self, name: &str) -> Option<unsafe extern "system" fn() -> isize> {
        let c = std::ffi::CString::new(name).unwrap();
        unsafe { GetProcAddress(self.0, PCSTR(c.as_ptr() as *const u8)) }
    }
    fn call_hresult(&self, name: &str) -> i32 {
        let f = self
            .export(name)
            .unwrap_or_else(|| panic!("A.6: rpy_tip.dll exports {name}"));
        let f: unsafe extern "system" fn() -> i32 = unsafe { std::mem::transmute(f) };
        unsafe { f() }
    }
}

impl Drop for Dll {
    fn drop(&mut self) {
        unsafe {
            let _ = FreeLibrary(self.0);
        }
    }
}

fn dll_path() -> std::path::PathBuf {
    bin_path("rpy_tip.dll")
}

fn clsid_key() -> String {
    format!(r"SOFTWARE\Classes\CLSID\{}", guid_braced(&CLSID_TEXT_SERVICE))
}

fn tip_key() -> String {
    format!(r"SOFTWARE\Microsoft\CTF\TIP\{}", guid_braced(&CLSID_TEXT_SERVICE))
}

#[test]
fn c55_dll_exports() {
    let dll = Dll::load(&dll_path());
    for name in [
        "DllGetClassObject",
        "DllCanUnloadNow",
        "DllRegisterServer",
        "DllUnregisterServer",
    ] {
        assert!(dll.export(name).is_some(), "A.6: rpy_tip.dll exports {name}");
    }
}

// ----------------------------------------------------------------------------- C-56 / C-57 / E-23

#[test]
fn c56_c57_e23_register_and_unregister() {
    let path = dll_path();
    let existed = hklm_key_exists(&clsid_key());
    let dll = Dll::load(&path);
    if !is_elevated() {
        // Not elevated: HKLM is not writable, so registration must fail and roll back (E-23).
        let hr = dll.call_hresult("DllRegisterServer");
        assert!(
            hr < 0,
            "C-56/E-23: DllRegisterServer without elevation returns a failing HRESULT, got {hr:#x}"
        );
        if !existed {
            assert!(
                !hklm_key_exists(&clsid_key()),
                "C-56/E-23: a failed registration is rolled back"
            );
        }
        let hr = dll.call_hresult("DllUnregisterServer");
        if !existed {
            assert_eq!(hr, 0, "C-57: S_OK when nothing is registered");
        }
        return;
    }
    assert!(
        !existed,
        "C-56: RustPinyin is already registered on this machine; uninstall it or run the suite non-elevated so this test does not repoint the registration"
    );
    let hr = dll.call_hresult("DllRegisterServer");
    assert_eq!(hr, 0, "C-56: DllRegisterServer succeeds when elevated");
    let server = hklm_string(&format!(r"{}\InprocServer32", clsid_key()), "").expect("C-56: InprocServer32 written");
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap().to_string_lossy().to_lowercase();
    assert_eq!(
        canon(Path::new(&server)),
        canon(&path),
        "C-56: InprocServer32 is the DLL's own full path"
    );
    assert_eq!(
        hklm_string(&format!(r"{}\InprocServer32", clsid_key()), "ThreadingModel").as_deref(),
        Some("Apartment"),
        "C-56: ThreadingModel=Apartment"
    );
    let profile = format!(
        r"{}\LanguageProfile\0x00000804\{}",
        tip_key(),
        guid_braced(&GUID_PROFILE)
    );
    assert!(hklm_key_exists(&profile), "C-56: profile registered for 0x0804");
    for cat in categories() {
        let a = format!(
            r"{}\Category\Item\{}\{}",
            tip_key(),
            guid_braced(&CLSID_TEXT_SERVICE),
            guid_braced(&cat)
        );
        let b = format!(
            r"{}\Category\Category\{}\{}",
            tip_key(),
            guid_braced(&cat),
            guid_braced(&CLSID_TEXT_SERVICE)
        );
        assert!(
            hklm_key_exists(&a) || hklm_key_exists(&b),
            "C-56: category {} registered",
            guid_braced(&cat)
        );
    }
    assert_eq!(dll.call_hresult("DllRegisterServer"), 0, "C-56: idempotent");
    assert_eq!(
        dll.call_hresult("DllUnregisterServer"),
        0,
        "C-57: DllUnregisterServer succeeds"
    );
    assert!(!hklm_key_exists(&clsid_key()), "C-57: COM registration removed");
    assert!(!hklm_key_exists(&profile), "C-57: profile removed");
    assert_eq!(
        dll.call_hresult("DllUnregisterServer"),
        0,
        "C-57: idempotent, S_OK when nothing is registered"
    );
}

// ----------------------------------------------------------------------------- INV-15 (load)

#[test]
fn inv15_loading_dll_has_no_process_wide_side_effects() {
    use windows::Win32::System::Diagnostics::Debug::{GetErrorMode, SetUnhandledExceptionFilter};
    use windows::Win32::UI::HiDpi::{GetAwarenessFromDpiAwarenessContext, GetThreadDpiAwarenessContext};
    let path = dll_path();
    let snapshot = || unsafe {
        let prev = SetUnhandledExceptionFilter(None);
        SetUnhandledExceptionFilter(prev);
        let filter = prev.map(|f| f as usize).unwrap_or(0);
        (
            GetErrorMode(),
            GetAwarenessFromDpiAwarenessContext(GetThreadDpiAwarenessContext()).0,
            filter,
        )
    };
    let before = snapshot();
    {
        let dll = Dll::load(&path);
        let _ = dll.call_hresult("DllCanUnloadNow");
        assert_eq!(
            snapshot(),
            before,
            "INV-15/C-68: loading the TIP changes no process-wide state"
        );
    }
    assert_eq!(snapshot(), before, "INV-15: unloading changes nothing either");
}
