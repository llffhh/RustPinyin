//! Registration (C-56, C-57): the in-process COM entry under HKLM, and the TSF profile and categories through
//! the TSF managers. The TSF registry keys are written by TSF itself, never by this code (C-56). Every failure
//! rolls back what was done and returns the failing HRESULT (E-23).

use std::sync::atomic::{AtomicUsize, Ordering};

use windows::Win32::Foundation::{HMODULE, WIN32_ERROR};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize,
};
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    GetModuleFileNameW, GetModuleHandleExW,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
    RegCreateKeyExW, RegDeleteTreeW, RegOpenKeyExW, RegSetValueExW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::HKL;
use windows::Win32::UI::TextServices::{
    CLSID_TF_CategoryMgr, CLSID_TF_InputProcessorProfiles, ITfCategoryMgr,
    ITfInputProcessorProfileMgr,
};
use windows::core::{GUID, HSTRING, PCWSTR};

use crate::{CLSID_TEXT_SERVICE, PROFILE_DESCRIPTION, RegistrationPlan, registration_plan};

/// Objects of this DLL that are alive (for `DllCanUnloadNow`). Every COM object type of the DLL holds an `Alive`.
static LIVE: AtomicUsize = AtomicUsize::new(0);
/// Server locks taken through `IClassFactory::LockServer(TRUE)` and not yet released (fix_note.md §4 item 3).
static LOCKS: AtomicUsize = AtomicUsize::new(0);

pub fn live_objects() -> usize {
    LIVE.load(Ordering::SeqCst)
}

pub fn server_locks() -> usize {
    LOCKS.load(Ordering::SeqCst)
}

/// True while anything of this DLL is in use: a COM object, a server lock or a candidate window (fix_note.md §4
/// item 3). `DllCanUnloadNow` returns S_FALSE then, so COM does not unload the DLL under a live reference.
pub fn in_use() -> bool {
    live_objects() + server_locks() + crate::window::windows_alive() != 0
}

/// Counts one object of this DLL for as long as the guard lives. A COM object type keeps one in a field, so the
/// count falls when the object is freed, that is, at its last `Release`.
#[derive(Debug)]
pub struct Alive(&'static AtomicUsize);

impl Alive {
    /// Counts one live COM object of this DLL.
    pub fn new() -> Alive {
        Alive::on(&LIVE)
    }

    fn on(counter: &'static AtomicUsize) -> Alive {
        counter.fetch_add(1, Ordering::SeqCst);
        Alive(counter)
    }
}

impl Drop for Alive {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// `IClassFactory::LockServer`: a lock keeps the server loaded until it is released with `lock == false`.
pub fn server_lock(lock: bool) {
    lock_on(&LOCKS, lock);
}

/// Takes or releases one lock on `counter`. A release without a matching lock does nothing.
fn lock_on(counter: &AtomicUsize, lock: bool) {
    if lock {
        counter.fetch_add(1, Ordering::SeqCst);
    } else {
        let _ = counter.try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1));
    }
}

/// `ERROR_FILE_NOT_FOUND`.
const ERROR_FILE_NOT_FOUND: u32 = 2;
/// `RPC_E_CHANGED_MODE`: the thread already has another apartment model, which is fine.
const RPC_E_CHANGED_MODE: i32 = 0x8001_0106u32 as i32;

/// Converts a Win32 error into a failing HRESULT (`HRESULT_FROM_WIN32`). Zero maps to S_OK.
fn hr_of_win32(e: WIN32_ERROR) -> i32 {
    if e.0 == 0 {
        0
    } else {
        ((e.0 & 0xFFFF) | 0x8007_0000) as i32
    }
}

fn hr_of(e: &windows::core::Error) -> i32 {
    e.code().0
}

fn clsid_key() -> String {
    format!(r"SOFTWARE\Classes\CLSID\{}", braced(&CLSID_TEXT_SERVICE))
}

fn inproc_key() -> String {
    format!(r"{}\InprocServer32", clsid_key())
}

/// `{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}`.
pub fn braced(g: &GUID) -> String {
    let v = g.to_u128();
    format!(
        "{{{:08X}-{:04X}-{:04X}-{:04X}-{:012X}}}",
        (v >> 96) as u32,
        (v >> 80) as u16,
        (v >> 64) as u16,
        (v >> 48) as u16,
        v & 0xFFFF_FFFF_FFFF
    )
}

/// The full path of this DLL (C-56: `InprocServer32` is the DLL's own path).
pub fn module_path() -> Result<String, i32> {
    let module = module_handle();
    if module.0.is_null() {
        return Err(hr_of_win32(WIN32_ERROR(ERROR_FILE_NOT_FOUND)));
    }
    let mut buf = vec![0u16; 1024];
    // SAFETY: `buf` is writable for its full length.
    let len = unsafe { GetModuleFileNameW(Some(module), &mut buf) } as usize;
    if len == 0 || len >= buf.len() {
        return Err(hr_of_win32(WIN32_ERROR(ERROR_FILE_NOT_FOUND)));
    }
    Ok(String::from_utf16_lossy(&buf[..len]))
}

/// Creates or opens a key under HKLM for writing and returns it.
fn create_key(subkey: &str) -> Result<HKEY, i32> {
    let mut key = HKEY::default();
    let name = HSTRING::from(subkey);
    // SAFETY: `name` is a valid wide string; `key` receives an open handle that the caller closes.
    let rc = unsafe {
        RegCreateKeyExW(
            HKEY_LOCAL_MACHINE,
            &name,
            Some(0),
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut key,
            None,
        )
    };
    if rc.is_ok() {
        Ok(key)
    } else {
        Err(hr_of_win32(rc))
    }
}

/// Writes a REG_SZ value (`""` names the default value).
fn set_string(key: HKEY, name: &str, value: &str) -> Result<(), i32> {
    let name = HSTRING::from(name);
    let wide: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes: Vec<u8> = wide.iter().flat_map(|u| u.to_le_bytes()).collect();
    // SAFETY: `key` is open; `bytes` lives for the call and holds the NUL-terminated wide string.
    let rc = unsafe { RegSetValueExW(key, &name, Some(0), REG_SZ, Some(&bytes)) };
    if rc.is_ok() {
        Ok(())
    } else {
        Err(hr_of_win32(rc))
    }
}

/// Deletes a key tree under HKLM. A key that is not there is not an error.
fn delete_tree(subkey: &str) -> Result<(), i32> {
    let name = HSTRING::from(subkey);
    // SAFETY: `name` is a valid wide string.
    let rc = unsafe { RegDeleteTreeW(HKEY_LOCAL_MACHINE, &name) };
    if rc.is_ok() || rc.0 == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        Err(hr_of_win32(rc))
    }
}

fn key_exists(subkey: &str) -> bool {
    let name = HSTRING::from(subkey);
    let mut key = HKEY::default();
    // SAFETY: `name` is valid; a successful open is closed below.
    let rc = unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, &name, Some(0), KEY_READ, &mut key) };
    if rc.is_ok() {
        // SAFETY: `key` was opened above and is closed exactly once.
        unsafe {
            let _ = RegCloseKey(key);
        }
        true
    } else {
        false
    }
}

/// Writes the COM class entry (C-56).
fn write_inproc(dll: &str) -> Result<(), i32> {
    let clsid = create_key(&clsid_key())?;
    let result = set_string(clsid, "", PROFILE_DESCRIPTION);
    // SAFETY: `clsid` is open.
    unsafe {
        let _ = RegCloseKey(clsid);
    }
    result?;
    let inproc = create_key(&inproc_key())?;
    let result = set_string(inproc, "", dll)
        .and_then(|()| set_string(inproc, "ThreadingModel", "Apartment"));
    // SAFETY: `inproc` is open.
    unsafe {
        let _ = RegCloseKey(inproc);
    }
    result
}

/// Initialises COM for this call. Returns whether this call must balance it with `CoUninitialize`.
struct ComScope {
    balance: bool,
}

impl ComScope {
    fn enter() -> Result<ComScope, i32> {
        // SAFETY: plain COM initialisation for this thread.
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if hr.is_ok() {
            Ok(ComScope { balance: true })
        } else if hr.0 == RPC_E_CHANGED_MODE {
            Ok(ComScope { balance: false })
        } else {
            Err(hr.0)
        }
    }
}

impl Drop for ComScope {
    fn drop(&mut self) {
        if self.balance {
            // SAFETY: balances the successful CoInitializeEx above.
            unsafe { CoUninitialize() };
        }
    }
}

/// Registers the profile and the categories through the TSF managers (C-56).
fn register_tsf(plan: &RegistrationPlan, dll: &str) -> Result<(), i32> {
    let _com = ComScope::enter()?;
    // SAFETY: CoCreateInstance with the TSF manager class ids; the interfaces are released by their wrappers.
    let profiles: ITfInputProcessorProfileMgr =
        unsafe { CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER) }
            .map_err(|e| hr_of(&e))?;
    let desc: Vec<u16> = plan.description.encode_utf16().collect();
    let icon: Vec<u16> = dll.encode_utf16().collect();
    // SAFETY: the slices live for the call; the GUID pointers refer to constants.
    // dwPreferredLayout is -1 (no preference), enabled by default, no extra flags (C-56).
    unsafe {
        profiles.RegisterProfile(
            &plan.clsid,
            plan.langid,
            &plan.profile,
            &desc,
            &icon,
            plan.icon_index,
            HKL::default(),
            u32::MAX,
            true,
            0,
        )
    }
    .map_err(|e| hr_of(&e))?;

    // SAFETY: CoCreateInstance with the category manager class id.
    let categories: ITfCategoryMgr =
        unsafe { CoCreateInstance(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER) }
            .map_err(|e| hr_of(&e))?;
    for cat in &plan.categories {
        // SAFETY: the GUID pointers refer to values that live for the call.
        unsafe { categories.RegisterCategory(&plan.clsid, cat, &plan.clsid) }
            .map_err(|e| hr_of(&e))?;
    }
    Ok(())
}

/// Removes the TSF profile and categories. Errors are ignored: a missing registration is not a failure.
fn unregister_tsf(plan: &RegistrationPlan) {
    let Ok(_com) = ComScope::enter() else {
        return;
    };
    // SAFETY: CoCreateInstance with the TSF manager class ids.
    if let Ok(profiles) = unsafe {
        CoCreateInstance::<_, ITfInputProcessorProfileMgr>(
            &CLSID_TF_InputProcessorProfiles,
            None,
            CLSCTX_INPROC_SERVER,
        )
    } {
        // SAFETY: the GUID pointers refer to constants that live for the call.
        let _ = unsafe { profiles.UnregisterProfile(&plan.clsid, plan.langid, &plan.profile, 0) };
    }
    // SAFETY: CoCreateInstance with the category manager class id.
    if let Ok(categories) = unsafe {
        CoCreateInstance::<_, ITfCategoryMgr>(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)
    } {
        for cat in &plan.categories {
            // SAFETY: the GUID pointers refer to values that live for the call.
            let _ = unsafe { categories.UnregisterCategory(&plan.clsid, cat, &plan.clsid) };
        }
    }
}

/// C-56: registers everything, or rolls back and returns the failing HRESULT (E-23).
pub fn register() -> Result<(), i32> {
    let plan = registration_plan();
    let dll = module_path()?;
    let attempt = write_inproc(&dll).and_then(|()| register_tsf(&plan, &dll));
    if let Err(hr) = attempt {
        unregister_tsf(&plan);
        let _ = delete_tree(&clsid_key());
        return Err(hr);
    }
    Ok(())
}

/// C-57: removes everything `register` added. Returns S_OK when nothing is registered.
pub fn unregister() -> Result<(), i32> {
    let plan = registration_plan();
    unregister_tsf(&plan);
    if key_exists(&clsid_key()) {
        delete_tree(&clsid_key())?;
    }
    Ok(())
}

/// This DLL's module handle, from an address inside it. The handle is not reference-counted.
pub fn module_handle() -> HMODULE {
    let mut module = HMODULE::default();
    // SAFETY: with FROM_ADDRESS the name argument is an address inside this module.
    let _ = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(module_handle as *const () as *const u16),
            &mut module,
        )
    };
    module
}

/// `CLASS_E_CLASSNOTAVAILABLE`, for a class id this DLL does not serve.
pub const CLASS_E_CLASSNOTAVAILABLE: i32 = 0x8004_0111u32 as i32;
/// `E_POINTER`, for a null out pointer.
pub const E_POINTER: i32 = 0x8000_4003u32 as i32;

#[cfg(test)]
mod tests {
    use super::*;

    // Each test has its own counter, so the tests do not race on the DLL's global counts.
    static ALIVE_COUNT: AtomicUsize = AtomicUsize::new(0);
    static LOCK_COUNT: AtomicUsize = AtomicUsize::new(0);

    #[test]
    fn an_alive_guard_counts_while_it_lives() {
        let first = Alive::on(&ALIVE_COUNT);
        assert_eq!(ALIVE_COUNT.load(Ordering::SeqCst), 1);
        let second = Alive::on(&ALIVE_COUNT);
        assert_eq!(ALIVE_COUNT.load(Ordering::SeqCst), 2);
        drop(first);
        assert_eq!(ALIVE_COUNT.load(Ordering::SeqCst), 1);
        drop(second);
        assert_eq!(ALIVE_COUNT.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_server_lock_is_counted_and_a_release_without_a_lock_does_nothing() {
        lock_on(&LOCK_COUNT, false);
        assert_eq!(LOCK_COUNT.load(Ordering::SeqCst), 0, "no underflow");
        lock_on(&LOCK_COUNT, true);
        lock_on(&LOCK_COUNT, true);
        assert_eq!(LOCK_COUNT.load(Ordering::SeqCst), 2);
        lock_on(&LOCK_COUNT, false);
        lock_on(&LOCK_COUNT, false);
        lock_on(&LOCK_COUNT, false);
        assert_eq!(LOCK_COUNT.load(Ordering::SeqCst), 0);
    }
}
