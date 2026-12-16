//! `rpy-tip` — the TSF text service DLL (design.md A.6, C-55 to C-69).
//!
//! The DLL exports the four COM entry points. Each one runs inside `ffi_guard` (C-68), so no panic crosses
//! the boundary. Loading the DLL changes no process-wide state (INV-15): it sets no error mode, no DPI
//! awareness and no exception filter.

/// Marks a COM object type as usable across threads for the `implement` macro. TSF creates these objects
/// with `ThreadingModel=Apartment` and calls every method on the thread that owns them. The state is never
/// shared with another thread, which is the contract this marker relies on (C-58).
#[allow(unused_macros)]
macro_rules! apartment_bound {
    ($($t:ty),+ $(,)?) => {
        $(
            // SAFETY: see the macro comment; the object is only ever used on its apartment thread.
            unsafe impl Send for $t {}
            // SAFETY: see the macro comment; the object is only ever used on its apartment thread.
            unsafe impl Sync for $t {}
        )+
    };
}

#[cfg(windows)]
#[inline]
pub(crate) fn current_thread_id() -> u32 {
    // SAFETY: plain Win32 query returning the calling OS thread ID.
    unsafe { windows::Win32::System::Threading::GetCurrentThreadId() }
}

/// Verifies that an `apartment_bound!` COM object is invoked on its owning STA thread (SEC-13).
#[cfg(windows)]
#[inline]
pub(crate) fn check_apartment(owner_tid: u32) -> windows_core::Result<()> {
    if current_thread_id() == owner_tid {
        Ok(())
    } else {
        Err(windows_core::Error::from(
            windows::Win32::Foundation::RPC_E_WRONG_THREAD,
        ))
    }
}

pub mod data;
pub mod host;
pub mod keymap;
pub mod layout;

#[cfg(windows)]
mod accent;
#[cfg(windows)]
mod broker_link;
#[cfg(windows)]
mod compartment;
#[cfg(windows)]
mod display;
#[cfg(windows)]
mod edit;
#[cfg(windows)]
mod factory;
#[cfg(windows)]
mod input_scope;
#[cfg(windows)]
mod register;
#[cfg(windows)]
mod render;
#[cfg(windows)]
mod service;
#[cfg(windows)]
mod ui_element;
#[cfg(windows)]
mod uia;
#[cfg(windows)]
mod window;

/// The test seam (fix_note.md §6). Compiled only with the `test-seam` feature, so the release DLL has no such export.
#[cfg(all(windows, feature = "test-seam"))]
mod seam;

use windows_core::GUID;

/// C-55: the text service class id.
pub const CLSID_TEXT_SERVICE: GUID = GUID::from_u128(0xB7E3A1C4_5D2F_4E86_9B0A_3C7F1D2E8A65);
/// C-55: the input profile id.
pub const GUID_PROFILE: GUID = GUID::from_u128(0xE4C2F9A7_1B3D_4A58_8C6E_0F9D2B7A1C34);
/// C-55: the display attribute for the inline composition (dotted underline).
pub const GUID_DISPLAY_ATTRIBUTE_INPUT: GUID =
    GUID::from_u128(0x5A1D7E3C_9F42_4B0E_A6C8_2D4E7F9B1A53);
/// C-55: the preserved key Ctrl+Shift+F (C-60).
pub const GUID_PRESERVED_KEY_SCRIPT: GUID = GUID::from_u128(0xC93B5E17_2A6D_4F08_B1E4_7D85A0C3F962);
/// C-55: zh-CN.
pub const LANGID_ZH_CN: u16 = 0x0804;

/// The description shown for the profile (C-55).
pub const PROFILE_DESCRIPTION: &str = "RustPinyin";

/// C-55: what `DllRegisterServer` registers.
#[derive(Debug, Clone, PartialEq)]
pub struct RegistrationPlan {
    pub clsid: GUID,
    pub profile: GUID,
    pub langid: u16,
    pub description: String,
    pub icon_index: u32,
    pub threading_model: &'static str,
    pub categories: Vec<GUID>,
}

/// C-55: the registration plan. The category ids are the TSF `GUID_TFCAT_*` values.
#[cfg(windows)]
pub fn registration_plan() -> RegistrationPlan {
    use windows::Win32::UI::TextServices::{
        GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER, GUID_TFCAT_TIP_KEYBOARD, GUID_TFCAT_TIPCAP_COMLESS,
        GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT, GUID_TFCAT_TIPCAP_INPUTMODECOMPARTMENT,
        GUID_TFCAT_TIPCAP_SECUREMODE, GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
        GUID_TFCAT_TIPCAP_UIELEMENTENABLED,
    };
    RegistrationPlan {
        clsid: CLSID_TEXT_SERVICE,
        profile: GUID_PROFILE,
        langid: LANGID_ZH_CN,
        description: PROFILE_DESCRIPTION.to_string(),
        icon_index: 0,
        threading_model: "Apartment",
        categories: vec![
            GUID_TFCAT_TIP_KEYBOARD,
            GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER,
            GUID_TFCAT_TIPCAP_UIELEMENTENABLED,
            GUID_TFCAT_TIPCAP_SECUREMODE,
            GUID_TFCAT_TIPCAP_COMLESS,
            GUID_TFCAT_TIPCAP_INPUTMODECOMPARTMENT,
            GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT,
            GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
        ],
    }
}

/// C-68: runs a COM method body that holds no session state under `catch_unwind`. A caught panic returns
/// `E_FAIL` (C-45) and never escapes the method.
#[cfg(windows)]
pub(crate) fn com_guard<T>(f: impl FnOnce() -> windows_core::Result<T>) -> windows_core::Result<T> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(r) => r,
        Err(_) => Err(windows_core::Error::from(windows_core::HRESULT(
            0x8000_4005u32 as i32,
        ))),
    }
}

/// `E_FAIL`, returned by the exports when the guarded body panics (C-45).
#[cfg(windows)]
const E_FAIL: i32 = 0x8000_4005u32 as i32;

/// Exported: returns the class factory for the text service (A.6).
///
/// # Safety
/// Called by COM with valid pointers, as the COM contract requires.
#[cfg(windows)]
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(
    rclsid: *const GUID,
    riid: *const GUID,
    ppv: *mut *mut core::ffi::c_void,
) -> i32 {
    rpy_core::ffi_guard(std::panic::AssertUnwindSafe(|| {
        // SAFETY: COM passes valid GUID pointers and an out pointer for the call.
        unsafe { factory::class_object(rclsid, riid, ppv) }
    }))
}

/// The module entry body (fix_note.md §4 item 2). When the image is unmapped (`DLL_PROCESS_DETACH` with a null
/// `lpReserved`), the window class this image registered is removed, so no later load of the DLL finds a class whose
/// window procedure lies in unmapped code (C-68). Attaching and the thread notifications change nothing (INV-15), so
/// they are ignored. Process termination (`lpReserved` not null) is left to the OS.
///
/// This function is deliberately not `#[no_mangle]`. rustc exports every `no_mangle` item of a cdylib, which would
/// add `DllMain` to the export table; A.6 allows exactly four exports. The CRT entry (`_DllMainCRTStartup`) finds the
/// symbol `DllMain` by name at link time, and `DllMain` is the trampoline below, a plain global symbol that no export
/// list names. The linker entry point is unchanged, so the CRT initialisation and teardown run as before.
#[cfg(windows)]
extern "system" fn dll_main(
    _hinst: windows::Win32::Foundation::HINSTANCE,
    _reason: u32,
    _reserved: *mut std::ffi::c_void,
) -> windows_core::BOOL {
    // SEC-04: never call `user32!UnregisterClassW` (or any user32 API) inside `DllMain` under the OS Loader Lock.
    // Candidate window class cleanup is handled outside DllMain in `window::register_class` on reload.
    windows_core::BOOL(1)
}

// The symbol `DllMain` for the CRT entry (not an export): a tail jump to `dll_main`. The Windows x64 and ARM64
// calling conventions pass the three arguments in registers, so a jump forwards them unchanged, and the stack is
// left as the CRT built it.
#[cfg(all(windows, target_arch = "x86_64"))]
core::arch::global_asm!(
    ".text",
    ".globl DllMain",
    "DllMain:",
    "jmp {entry}",
    entry = sym dll_main,
);

#[cfg(all(windows, target_arch = "aarch64"))]
core::arch::global_asm!(
    ".text",
    ".globl DllMain",
    "DllMain:",
    "b {entry}",
    entry = sym dll_main,
);

#[cfg(all(windows, not(any(target_arch = "x86_64", target_arch = "aarch64"))))]
compile_error!(
    "rpy-tip supports x86_64 and aarch64 Windows targets (the DllMain trampoline is per architecture)"
);

/// Exported: S_OK when no object of this DLL is alive, no server lock is held and no candidate window exists (A.6,
/// C-68). Otherwise S_FALSE, so COM keeps the DLL loaded (fix_note.md §4 item 3).
#[cfg(windows)]
#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> i32 {
    rpy_core::ffi_guard(|| {
        if register::in_use() {
            1
        } else {
            // C-68 / SEC-04: unregister the window class outside DllMain (never under the OS Loader Lock)
            // once no COM objects, server locks, or candidate windows remain. If the host keeps the DLL
            // loaded after S_OK, `register_class()` re-registers the class on next window creation.
            window::unregister_class(register::module_handle().into());
            0
        }
    })
}

/// Exported: C-56. Registers the COM class and the TSF profile and categories, or rolls back and returns a
/// failing HRESULT (E-23).
#[cfg(windows)]
#[unsafe(no_mangle)]
pub extern "system" fn DllRegisterServer() -> i32 {
    rpy_core::ffi_guard(|| match register::register() {
        Ok(()) => 0,
        Err(hr) => {
            if hr < 0 {
                hr
            } else {
                E_FAIL
            }
        }
    })
}

/// Exported: C-57. Removes everything `DllRegisterServer` added. Idempotent.
#[cfg(windows)]
#[unsafe(no_mangle)]
pub extern "system" fn DllUnregisterServer() -> i32 {
    rpy_core::ffi_guard(|| match register::unregister() {
        Ok(()) => 0,
        Err(hr) => {
            if hr < 0 {
                hr
            } else {
                E_FAIL
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_match_the_design() {
        assert_eq!(LANGID_ZH_CN, 0x0804);
        assert_ne!(CLSID_TEXT_SERVICE, GUID_PROFILE);
        assert_ne!(GUID_DISPLAY_ATTRIBUTE_INPUT, GUID_PRESERVED_KEY_SCRIPT);
        assert_eq!(PROFILE_DESCRIPTION, "RustPinyin");
    }
}
