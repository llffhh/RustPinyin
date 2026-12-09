//! The class factory for the text service (C-55, `DllGetClassObject`). It serves only `CLSID_TEXT_SERVICE`
//! and refuses aggregation.

use std::ffi::c_void;
use std::ptr::null_mut;

use windows::Win32::Foundation::CLASS_E_NOAGGREGATION;
use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl};
use windows::core::{BOOL, Error, GUID, HRESULT, IUnknown, Interface, Ref, Result, implement};

use crate::CLSID_TEXT_SERVICE;
use crate::register::{Alive, CLASS_E_CLASSNOTAVAILABLE, E_POINTER};
use crate::service::TextService;

/// The class factory. It counts itself while it is referenced, so `DllCanUnloadNow` sees it (fix_note.md §3.4).
#[implement(IClassFactory)]
pub struct ClassFactory {
    _alive: Alive,
}

impl ClassFactory {
    fn new() -> ClassFactory {
        ClassFactory {
            _alive: Alive::new(),
        }
    }
}

apartment_bound!(ClassFactory);

impl IClassFactory_Impl for ClassFactory_Impl {
    fn CreateInstance(
        &self,
        punkouter: Ref<IUnknown>,
        riid: *const GUID,
        ppvobject: *mut *mut c_void,
    ) -> Result<()> {
        // C-68: a panic in the body becomes E_FAIL and never unwinds into COM.
        crate::com_guard(|| {
            if ppvobject.is_null() || riid.is_null() {
                return Err(Error::from(HRESULT(E_POINTER)));
            }
            // SAFETY: COM passes a valid out pointer; it is cleared before anything can fail.
            unsafe { *ppvobject = null_mut() };
            if punkouter.is_some() {
                return Err(Error::from(CLASS_E_NOAGGREGATION));
            }
            let unk: IUnknown = TextService::new().into();
            // SAFETY: `riid` is the id COM passed; `ppvobject` is the out pointer checked above.
            unsafe { unk.query(riid, ppvobject) }.ok()
        })
    }

    fn LockServer(&self, flock: BOOL) -> Result<()> {
        // C-55, fix_note.md §3.4: a lock keeps the server loaded (DllCanUnloadNow answers S_FALSE) until released.
        crate::com_guard(|| {
            crate::register::server_lock(flock.as_bool());
            Ok(())
        })
    }
}

/// The body of `DllGetClassObject`. Returns an HRESULT.
///
/// # Safety
/// `rclsid`, `riid` and `ppv` are the pointers COM passed to `DllGetClassObject`.
pub unsafe fn class_object(rclsid: *const GUID, riid: *const GUID, ppv: *mut *mut c_void) -> i32 {
    if ppv.is_null() || riid.is_null() {
        return E_POINTER;
    }
    // SAFETY: the out pointer is valid per the caller's contract; it is cleared first.
    unsafe { *ppv = null_mut() };
    // SAFETY: `rclsid` is a GUID pointer from COM, or null.
    let wanted = unsafe { rclsid.as_ref() };
    if wanted != Some(&CLSID_TEXT_SERVICE) {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    let factory: IClassFactory = ClassFactory::new().into();
    // SAFETY: `riid` and `ppv` are valid per the caller's contract.
    unsafe { factory.query(riid, ppv) }.0
}
