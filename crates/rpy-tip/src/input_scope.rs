//! INV-16, INV-20, C-58 and C-93: reads the focused context's InputScope and turns the result into the scope kinds
//! the host policy (C-44) distinguishes. The read is a read-only edit session on the context, as TSF requires for
//! properties whose values are per range. The mapping itself is `rpy_core::scopes_from_query`, so every failed read
//! becomes `[Private]`: the field composes, but never learns and sends no `Learn` (INV-20). A context with no input
//! scope, or an empty one, is an ordinary field.

use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::null_mut;
use std::rc::Rc;

use rpy_core::{ScopeKind, ScopeQuery, scopes_from_query};
use windows::Win32::System::Com::CoTaskMemFree;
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
    /// The context has no input scope property, or its value is empty.
    NotSet,
    /// Getting the property, its value, the `ITfInputScope` interface or its list failed.
    Failed,
}

/// The scope kinds of the focused context (C-58, C-93), read in a read-only edit session with the given thread
/// id. A read that cannot run at all (the session is refused) is a failed read.
pub fn read_scopes(ctx: &ITfContext, tid: u32) -> Vec<ScopeKind> {
    let found: Rc<RefCell<Option<Found>>> = Rc::default();
    let sink = found.clone();
    let ctx2 = ctx.clone();
    let ran = edit::run(ctx, tid, true, move |ec| {
        *sink.borrow_mut() = Some(read_in_session(&ctx2, ec));
        Ok(())
    });
    let outcome = match ran {
        Ok(()) => found.borrow_mut().take().unwrap_or(Found::Failed),
        Err(_) => Found::Failed,
    };
    match outcome {
        Found::Values(values) => scopes_from_query(ScopeQuery::Read(&values)),
        Found::NotSet => scopes_from_query(ScopeQuery::NotSet),
        Found::Failed => scopes_from_query(ScopeQuery::Failed),
    }
}

/// Runs inside the session: the property value is an `ITfInputScope` (VT_UNKNOWN) listing the `IS_*` values.
fn read_in_session(ctx: &ITfContext, ec: u32) -> Found {
    // SAFETY: the GUID is a static; the call only queries the context.
    let Ok(prop) = (unsafe { ctx.GetAppProperty(&GUID_PROP_INPUTSCOPE) }) else {
        return Found::Failed;
    };
    let Ok(range) = edit::selection(ctx, ec) else {
        return Found::Failed;
    };
    // SAFETY: the range belongs to the session `ec`.
    let Ok(var) = (unsafe { prop.GetValue(ec, &range) }) else {
        return Found::Failed;
    };
    if var.is_empty() {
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
