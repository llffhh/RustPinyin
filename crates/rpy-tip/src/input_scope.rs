//! INV-16 and C-58: reads the focused context's InputScope and maps it to the scope kinds that the host policy
//! (C-44) distinguishes. The read is a read-only edit session on the context, as TSF requires for properties
//! whose values are per range. A context whose scope cannot be read, or that has no scope, is an ordinary field
//! (no scope kinds). Every failure path returns that empty list, so a read error never changes the policy.

use std::cell::RefCell;
use std::ffi::c_void;
use std::rc::Rc;

use rpy_core::ScopeKind;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::TextServices::{
    GUID_PROP_INPUTSCOPE, ITfContext, ITfInputScope, InputScope,
};
use windows::core::{IUnknown, Interface, Result};

use crate::edit;
use crate::host::scope_kind;

/// The scope kinds of the focused context, read in a read-only edit session with the given thread id.
pub fn read_scopes(ctx: &ITfContext, tid: u32) -> Vec<ScopeKind> {
    let found: Rc<RefCell<Vec<ScopeKind>>> = Rc::default();
    let sink = found.clone();
    let ctx2 = ctx.clone();
    let ran = edit::run(ctx, tid, true, move |ec| {
        let kinds = read_in_session(&ctx2, ec)?;
        *sink.borrow_mut() = kinds;
        Ok(())
    });
    if ran.is_err() {
        return Vec::new();
    }
    found.borrow().clone()
}

/// Runs inside the session: the property value is an `ITfInputScope` (VT_UNKNOWN) listing the `IS_*` values.
fn read_in_session(ctx: &ITfContext, ec: u32) -> Result<Vec<ScopeKind>> {
    // SAFETY: the GUID is a static; the call only queries the context.
    let prop = unsafe { ctx.GetAppProperty(&GUID_PROP_INPUTSCOPE) }?;
    let range = edit::selection(ctx, ec)?;
    // SAFETY: the range belongs to the session `ec`.
    let var: VARIANT = unsafe { prop.GetValue(ec, &range) }?;
    if var.is_empty() {
        return Ok(Vec::new());
    }
    let Ok(unk) = IUnknown::try_from(&var) else {
        return Ok(Vec::new());
    };
    let scopes: ITfInputScope = unk.cast()?;
    let mut list: *mut InputScope = std::ptr::null_mut();
    let mut count: u32 = 0;
    // SAFETY: the out pointers are valid for the call; the array is freed below with CoTaskMemFree.
    unsafe { scopes.GetInputScopes(&mut list, &mut count) }?;
    let mut kinds = Vec::new();
    if !list.is_null() {
        for i in 0..count as usize {
            // SAFETY: GetInputScopes returned `count` entries in the array it allocated.
            let value = unsafe { (*list.add(i)).0 };
            if let Some(kind) = scope_kind(value as u32) {
                kinds.push(kind);
            }
        }
        // SAFETY: the array was allocated by the callee with CoTaskMemAlloc and is released once.
        unsafe { CoTaskMemFree(Some(list as *const c_void)) };
    }
    Ok(kinds)
}
