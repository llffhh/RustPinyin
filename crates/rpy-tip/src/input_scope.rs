//! INV-16, INV-20, C-58 and C-93: reads the focused context's InputScope and turns the result into the scope kinds
//! the host policy (C-44) distinguishes. The read is a read-only edit session on the context, as TSF requires for
//! properties whose values are per range. The mapping itself is `rpy_core::scopes_from_query`, so a failed read
//! becomes `[Private]`: the field composes, but never learns and sends no `Learn` (INV-20).
//!
//! C-93 distinguishes three outcomes of the property read:
//! - `NotSet`: the context has no input-scope property, or its value is empty. A success code with no object
//!   (S_FALSE from `GetAppProperty`, which `windows` reports as an error whose code is a success code) is
//!   `NotSet`, and so is a `VT_NULL` or `VT_EMPTY` value. Such a field is an ordinary field.
//! - `Failed`: a call returned a failing HRESULT, or the value or its `ITfInputScope` list could not be read.
//! - `Values`: the `IS_*` values of the input scope.
//!
//! A read whose edit session the host refuses (E-26) gives no outcome at all. The caller then keeps the previous
//! policy and leaves it stale, so the next key re-reads the scope and no key is eaten meanwhile (C-93, INV-16).

use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::null_mut;
use std::rc::Rc;

use rpy_core::{ScopeKind, ScopeQuery, scopes_from_query};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Variant::{VARENUM, VT_EMPTY, VT_NULL};
use windows::Win32::UI::TextServices::{
    GUID_PROP_INPUTSCOPE, ITfContext, ITfInputScope, InputScope,
};
use windows::core::{IUnknown, Interface};

use crate::edit;

/// What the read inside the edit session found, before the C-93 mapping.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Found {
    /// The raw `IS_*` values of the input scope, in the order the property lists them.
    Values(Vec<i32>),
    /// The context has no input scope property, or its value is empty (C-93 `NotSet`).
    NotSet,
    /// Getting the property, its value, the `ITfInputScope` interface or its list failed.
    Failed,
}

/// The scope kinds of the focused context (C-58, C-93), read in a read-only edit session with the given thread
/// id. `None` means the host refused the session (E-26): the caller keeps the previous policy and stays stale.
pub fn read_scopes(ctx: &ITfContext, tid: u32) -> Option<Vec<ScopeKind>> {
    let found: Rc<RefCell<Option<Found>>> = Rc::default();
    let sink = found.clone();
    let ctx2 = ctx.clone();
    let ran = edit::run(ctx, tid, true, move |ec| {
        *sink.borrow_mut() = Some(read_in_session(&ctx2, ec));
        Ok(())
    });
    let outcome = found.borrow_mut().take();
    map_read(ran.is_ok(), outcome)
}

/// The C-93 mapping of one read. A refused session (`ran` false) gives `None`. A session that ran gives the scope
/// kinds of its outcome. A session that ran without recording an outcome is a failed read.
fn map_read(ran: bool, outcome: Option<Found>) -> Option<Vec<ScopeKind>> {
    if !ran {
        return None;
    }
    Some(match outcome.unwrap_or(Found::Failed) {
        Found::Values(values) => scopes_from_query(ScopeQuery::Read(&values)),
        Found::NotSet => scopes_from_query(ScopeQuery::NotSet),
        Found::Failed => scopes_from_query(ScopeQuery::Failed),
    })
}

/// Classifies the result of `GetAppProperty` (C-93). `Ok` carries the property object on. An `Err` whose code is a
/// success code (S_FALSE, or a success with a null object, which `windows` reports as `Error::empty()`) means the
/// property is not set. An `Err` with a failing code is a failed read.
fn classify_property<T>(r: windows::core::Result<T>) -> Result<T, Found> {
    match r {
        Ok(value) => Ok(value),
        Err(e) if e.code().is_ok() => Err(Found::NotSet),
        Err(_) => Err(Found::Failed),
    }
}

/// Whether a property value holds no scope: VT_EMPTY and VT_NULL both mean "its value is empty" (C-93).
fn value_is_empty(vt: VARENUM) -> bool {
    vt == VT_EMPTY || vt == VT_NULL
}

/// Runs inside the session: the property value is an `ITfInputScope` (VT_UNKNOWN) listing the `IS_*` values.
fn read_in_session(ctx: &ITfContext, ec: u32) -> Found {
    // SAFETY: the GUID is a static; the call only queries the context.
    let prop = match classify_property(unsafe { ctx.GetAppProperty(&GUID_PROP_INPUTSCOPE) }) {
        Ok(prop) => prop,
        Err(outcome) => return outcome,
    };
    let Ok(range) = edit::selection(ctx, ec) else {
        return Found::Failed;
    };
    // SAFETY: the range belongs to the session `ec`.
    let Ok(var) = (unsafe { prop.GetValue(ec, &range) }) else {
        return Found::Failed;
    };
    if value_is_empty(var.vt()) {
        return Found::NotSet;
    }
    let Ok(unk) = IUnknown::try_from(&var) else {
        return Found::Failed;
    };
    let Ok(scopes) = unk.cast::<ITfInputScope>() else {
        return Found::Failed;
    };
    match raw_values(&scopes) {
        Some(values) => Found::Values(values),
        None => Found::Failed,
    }
}

/// The `IS_*` values of an input scope, or None when `GetInputScopes` fails. The array the callee allocates is
/// released once, on every path that received one.
fn raw_values(scopes: &ITfInputScope) -> Option<Vec<i32>> {
    let mut list: *mut InputScope = null_mut();
    let mut count: u32 = 0;
    // SAFETY: the out pointers are valid for the call; the array is freed below with CoTaskMemFree.
    let hr = unsafe { scopes.GetInputScopes(&mut list, &mut count) };
    let values = match hr {
        Ok(()) if !list.is_null() => {
            // SAFETY: GetInputScopes returned `count` entries in the array it allocated.
            let values: Vec<i32> = (0..count as usize)
                .map(|i| unsafe { (*list.add(i)).0 })
                .collect();
            Some(values)
        }
        Ok(()) => Some(Vec::new()),
        Err(_) => None,
    };
    if !list.is_null() {
        // SAFETY: the array was allocated by the callee with CoTaskMemAlloc and is released once.
        unsafe { CoTaskMemFree(Some(list as *const c_void)) };
    }
    values
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG, S_FALSE};
    use windows::Win32::System::Variant::VT_UNKNOWN;
    use windows::core::Error;

    #[test]
    fn empty_error_is_not_set() {
        // `windows` reports a null object from a success HRESULT as `Error::empty()`, whose code is S_OK.
        let r: windows::core::Result<()> = Err(Error::empty());
        assert_eq!(classify_property(r), Err(Found::NotSet));
    }

    #[test]
    fn s_false_is_not_set() {
        // S_FALSE: the context owner does not support the property (C-93).
        let r: windows::core::Result<()> = Err(Error::from(S_FALSE));
        assert_eq!(classify_property(r), Err(Found::NotSet));
    }

    #[test]
    fn failing_codes_are_failed() {
        let r: windows::core::Result<()> = Err(Error::from(E_FAIL));
        assert_eq!(classify_property(r), Err(Found::Failed));
        let r: windows::core::Result<()> = Err(Error::from(E_INVALIDARG));
        assert_eq!(classify_property(r), Err(Found::Failed));
    }

    #[test]
    fn present_property_continues_the_read() {
        let r: windows::core::Result<u8> = Ok(7);
        assert_eq!(classify_property(r), Ok(7));
    }

    #[test]
    fn null_and_empty_values_are_not_set() {
        assert!(value_is_empty(VT_EMPTY));
        assert!(value_is_empty(VT_NULL));
        assert!(!value_is_empty(VT_UNKNOWN));
    }

    #[test]
    fn refused_session_gives_no_scopes() {
        assert_eq!(map_read(false, Some(Found::Values(vec![31]))), None);
        assert_eq!(map_read(false, Some(Found::Failed)), None);
        assert_eq!(map_read(false, None), None);
    }

    #[test]
    fn failed_read_is_private() {
        assert_eq!(
            map_read(true, Some(Found::Failed)),
            Some(vec![ScopeKind::Private])
        );
    }

    #[test]
    fn session_without_outcome_is_failed() {
        assert_eq!(map_read(true, None), Some(vec![ScopeKind::Private]));
    }

    #[test]
    fn not_set_is_an_ordinary_field() {
        assert_eq!(map_read(true, Some(Found::NotSet)), Some(Vec::new()));
    }

    #[test]
    fn password_value_is_password() {
        assert_eq!(
            map_read(true, Some(Found::Values(vec![31]))),
            Some(vec![ScopeKind::Password])
        );
    }
}
