//! C-76: the UI Automation provider of the candidate window. The window answers `WM_GETOBJECT` with a list element
//! (AutomationId `IME_Candidate_Window`, control type List) that has one ListItem per candidate on the page. Each item
//! reports its displayed text as Name, and its SelectionItem pattern reports IsSelected for the highlighted one.
//!
//! The providers hold only the window handle and, for items, the index. Every call reads the window's current
//! snapshot (`window::uia_snapshot`), so nothing here can go stale or touch the session.

use std::cell::RefCell;
use std::sync::{Arc, Mutex};

use windows::Win32::Foundation::{E_NOTIMPL, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayDestroy, SafeArrayPutElement};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    IRawElementProviderFragment, IRawElementProviderFragment_Impl, IRawElementProviderFragmentRoot,
    IRawElementProviderFragmentRoot_Impl, IRawElementProviderSimple,
    IRawElementProviderSimple_Impl, ISelectionItemProvider, ISelectionItemProvider_Impl,
    NavigateDirection, NavigateDirection_FirstChild, NavigateDirection_LastChild,
    NavigateDirection_NextSibling, NavigateDirection_Parent, NavigateDirection_PreviousSibling,
    ProviderOptions, ProviderOptions_ServerSideProvider, ProviderOptions_UseComThreading,
    UIA_AutomationIdPropertyId, UIA_ControlTypePropertyId, UIA_EVENT_ID,
    UIA_IsContentElementPropertyId, UIA_IsControlElementPropertyId,
    UIA_IsSelectionItemPatternAvailablePropertyId, UIA_ListControlTypeId,
    UIA_ListItemControlTypeId, UIA_NamePropertyId, UIA_PATTERN_ID, UIA_PROPERTY_ID,
    UIA_SelectionItem_ElementSelectedEventId, UIA_SelectionItemIsSelectedPropertyId,
    UIA_SelectionItemPatternId, UiaAppendRuntimeId, UiaClientsAreListening,
    UiaRaiseAutomationEvent, UiaRect, UiaReturnRawElementProvider,
};
use windows::core::{BOOL, Error, IUnknown, Interface, Result, implement};

use crate::compartment::variant_i4;
use crate::register::Alive;
use crate::window::{UiaSnapshot, select_candidate};

/// Thread-safe shared snapshot read by UIA providers (F-01).
pub type SharedSnapshot = Arc<Mutex<Option<UiaSnapshot>>>;

/// The AutomationId of the candidate list (C-76).
pub const LIST_AUTOMATION_ID: &str = "IME_Candidate_Window";

/// The list element: the root of the candidate window's UI Automation tree.
#[implement(
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    IRawElementProviderFragmentRoot
)]
pub struct ListProvider {
    hwnd: HWND,
    snapshot: SharedSnapshot,
    _alive: Alive,
}

/// One candidate of the list.
#[implement(
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    ISelectionItemProvider
)]
pub struct ItemProvider {
    hwnd: HWND,
    index: usize,
    snapshot: SharedSnapshot,
    _alive: Alive,
}

apartment_bound!(ListProvider, ItemProvider);

fn list_of(hwnd: HWND, snapshot: SharedSnapshot) -> ListProvider {
    ListProvider {
        hwnd,
        snapshot,
        _alive: Alive::new(),
    }
}

fn item_of(hwnd: HWND, index: usize, snapshot: SharedSnapshot) -> ItemProvider {
    ItemProvider {
        hwnd,
        index,
        snapshot,
        _alive: Alive::new(),
    }
}

/// A `VT_BOOL` variant.
fn variant_bool(v: bool) -> VARIANT {
    use std::mem::ManuallyDrop;
    use windows::Win32::Foundation::VARIANT_BOOL;
    use windows::Win32::System::Variant::{VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_BOOL};
    VARIANT {
        Anonymous: VARIANT_0 {
            Anonymous: ManuallyDrop::new(VARIANT_0_0 {
                vt: VT_BOOL,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: VARIANT_0_0_0 {
                    boolVal: VARIANT_BOOL(if v { -1 } else { 0 }),
                },
            }),
        },
    }
}

/// The screen rectangle of a UIA element, in UIA's floating-point form.
fn uia_rect(left: i32, top: i32, right: i32, bottom: i32) -> UiaRect {
    UiaRect {
        left: f64::from(left),
        top: f64::from(top),
        width: f64::from(right - left),
        height: f64::from(bottom - top),
    }
}

/// Reports the raw element `provider` to `event` when a client listens (C-76).
pub fn raise_list_event(hwnd: HWND, snapshot: SharedSnapshot, event: UIA_EVENT_ID) {
    let provider: IRawElementProviderSimple = list_of(hwnd, snapshot).into();
    raise(&provider, event);
}

/// Raises SelectionItem_ElementSelected for the candidate at `index`.
pub fn raise_item_selected(hwnd: HWND, snapshot: SharedSnapshot, index: usize) {
    let provider: IRawElementProviderSimple = item_of(hwnd, index, snapshot).into();
    raise(&provider, UIA_SelectionItem_ElementSelectedEventId);
}

fn raise(provider: &IRawElementProviderSimple, event: UIA_EVENT_ID) {
    // SAFETY: UI Automation is a system API; the provider is a live COM object for the call.
    unsafe {
        if UiaClientsAreListening().as_bool() {
            let _ = UiaRaiseAutomationEvent(provider, event);
        }
    }
}

/// The runtime id of a candidate: UiaAppendRuntimeId followed by the index, so that items are told apart.
fn runtime_id(index: usize) -> Result<*mut SAFEARRAY> {
    use windows::Win32::System::Variant::VT_I4;
    // SAFETY: creates a one-dimensional i32 array of two elements; destroyed on error, owned by UIA on Ok.
    let psa = unsafe { SafeArrayCreateVector(VT_I4, 0, 2) };
    if psa.is_null() {
        return Err(Error::from(E_NOTIMPL));
    }
    let first = UiaAppendRuntimeId as i32;
    let second = index as i32 + 1;
    let (i0, i1): (i32, i32) = (0, 1);
    // SAFETY: the array has two i32 elements, and the indices are in range.
    let filled = unsafe {
        SafeArrayPutElement(psa, &i0, &first as *const i32 as *const std::ffi::c_void).and_then(
            |()| SafeArrayPutElement(psa, &i1, &second as *const i32 as *const std::ffi::c_void),
        )
    };
    if let Err(e) = filled {
        // SAFETY: `psa` was allocated above and is not returned to the caller on error (F-32).
        unsafe {
            let _ = SafeArrayDestroy(psa);
        }
        return Err(e);
    }
    Ok(psa)
}

fn read_snapshot(slot: &SharedSnapshot) -> Option<UiaSnapshot> {
    slot.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn rect_of_item(snap: &UiaSnapshot, index: usize) -> Option<UiaRect> {
    snap.items
        .get(index)
        .map(|(_, r)| uia_rect(r.left, r.top, r.right, r.bottom))
}

// ----------------------------------------------------------------------------- the list element

impl IRawElementProviderSimple_Impl for ListProvider_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        crate::com_guard(
            || Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading),
        )
    }

    fn GetPatternProvider(&self, _patternid: UIA_PATTERN_ID) -> Result<IUnknown> {
        crate::com_guard(|| Err(Error::from(E_NOTIMPL)))
    }

    fn GetPropertyValue(&self, propertyid: UIA_PROPERTY_ID) -> Result<VARIANT> {
        crate::com_guard(|| {
            Ok(if propertyid == UIA_ControlTypePropertyId {
                variant_i4(UIA_ListControlTypeId.0)
            } else if propertyid == UIA_AutomationIdPropertyId {
                VARIANT::from(LIST_AUTOMATION_ID)
            } else if propertyid == UIA_IsControlElementPropertyId
                || propertyid == UIA_IsContentElementPropertyId
            {
                variant_bool(true)
            } else {
                VARIANT::default()
            })
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        crate::com_guard(|| Err(Error::from(E_NOTIMPL)))
    }
}

impl IRawElementProviderFragment_Impl for ListProvider_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        crate::com_guard(|| {
            if direction == NavigateDirection_FirstChild || direction == NavigateDirection_LastChild
            {
                let count = read_snapshot(&self.snapshot).map_or(0, |s| s.items.len());
                let index = if direction == NavigateDirection_FirstChild {
                    Some(0)
                } else {
                    count.checked_sub(1)
                };
                if let Some(i) = index.filter(|&i| i < count) {
                    return Ok(item_of(self.hwnd, i, self.snapshot.clone()).into());
                }
            }
            // The list has no parent or siblings inside the window.
            Err(Error::from(E_NOTIMPL))
        })
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        // The root has no runtime id; UIA then identifies it by its window.
        crate::com_guard(|| Err(Error::from(E_NOTIMPL)))
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        crate::com_guard(|| {
            let snap = read_snapshot(&self.snapshot).ok_or_else(|| Error::from(E_NOTIMPL))?;
            let b = snap.bounds;
            Ok(uia_rect(b.left, b.top, b.right, b.bottom))
        })
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        crate::com_guard(|| Ok(std::ptr::null_mut()))
    }

    fn SetFocus(&self) -> Result<()> {
        // The window never takes focus (C-70).
        crate::com_guard(|| Ok(()))
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        crate::com_guard(|| Ok(list_of(self.hwnd, self.snapshot.clone()).into()))
    }
}

impl IRawElementProviderFragmentRoot_Impl for ListProvider_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        crate::com_guard(|| {
            let snap = read_snapshot(&self.snapshot).ok_or_else(|| Error::from(E_NOTIMPL))?;
            let hit = (0..snap.items.len()).find(|&i| {
                rect_of_item(&snap, i).is_some_and(|r| {
                    x >= r.left && x < r.left + r.width && y >= r.top && y < r.top + r.height
                })
            });
            match hit {
                Some(i) => Ok(item_of(self.hwnd, i, self.snapshot.clone()).into()),
                None => Err(Error::from(E_NOTIMPL)),
            }
        })
    }

    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        crate::com_guard(|| Err(Error::from(E_NOTIMPL)))
    }
}

// ----------------------------------------------------------------------------- the candidates

impl IRawElementProviderSimple_Impl for ItemProvider_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        crate::com_guard(
            || Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading),
        )
    }

    fn GetPatternProvider(&self, patternid: UIA_PATTERN_ID) -> Result<IUnknown> {
        crate::com_guard(|| {
            if patternid == UIA_SelectionItemPatternId {
                let pattern: ISelectionItemProvider =
                    item_of(self.hwnd, self.index, self.snapshot.clone()).into();
                pattern.cast()
            } else {
                Err(Error::from(E_NOTIMPL))
            }
        })
    }

    fn GetPropertyValue(&self, propertyid: UIA_PROPERTY_ID) -> Result<VARIANT> {
        crate::com_guard(|| {
            let snap = read_snapshot(&self.snapshot);
            let name = snap
                .as_ref()
                .and_then(|s| s.items.get(self.index).map(|(t, _)| t.clone()));
            let highlighted = snap.as_ref().is_some_and(|s| s.highlight == self.index);
            Ok(if propertyid == UIA_ControlTypePropertyId {
                variant_i4(UIA_ListItemControlTypeId.0)
            } else if propertyid == UIA_NamePropertyId {
                match name {
                    Some(n) => VARIANT::from(n.as_str()),
                    None => VARIANT::default(),
                }
            } else if propertyid == UIA_IsSelectionItemPatternAvailablePropertyId {
                variant_bool(true)
            } else if propertyid == UIA_SelectionItemIsSelectedPropertyId {
                variant_bool(highlighted)
            } else if propertyid == UIA_IsControlElementPropertyId
                || propertyid == UIA_IsContentElementPropertyId
            {
                variant_bool(true)
            } else {
                VARIANT::default()
            })
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        crate::com_guard(|| Err(Error::from(E_NOTIMPL)))
    }
}

impl IRawElementProviderFragment_Impl for ItemProvider_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        crate::com_guard(|| {
            let count = read_snapshot(&self.snapshot).map_or(0, |s| s.items.len());
            let target = if direction == NavigateDirection_Parent {
                return Ok(list_of(self.hwnd, self.snapshot.clone()).into());
            } else if direction == NavigateDirection_NextSibling {
                Some(self.index + 1)
            } else if direction == NavigateDirection_PreviousSibling {
                self.index.checked_sub(1)
            } else {
                None
            };
            match target.filter(|&i| i < count) {
                Some(i) => Ok(item_of(self.hwnd, i, self.snapshot.clone()).into()),
                None => Err(Error::from(E_NOTIMPL)),
            }
        })
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        crate::com_guard(|| runtime_id(self.index))
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        crate::com_guard(|| {
            let snap = read_snapshot(&self.snapshot).ok_or_else(|| Error::from(E_NOTIMPL))?;
            rect_of_item(&snap, self.index).ok_or_else(|| Error::from(E_NOTIMPL))
        })
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        crate::com_guard(|| Ok(std::ptr::null_mut()))
    }

    fn SetFocus(&self) -> Result<()> {
        crate::com_guard(|| Ok(()))
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        crate::com_guard(|| Ok(list_of(self.hwnd, self.snapshot.clone()).into()))
    }
}

impl ISelectionItemProvider_Impl for ItemProvider_Impl {
    fn Select(&self) -> Result<()> {
        // Selecting a candidate commits it on the STA UI thread via window message (C-75, F-01).
        crate::com_guard(|| {
            if select_candidate(self.hwnd, self.index) {
                Ok(())
            } else {
                Err(Error::from(E_NOTIMPL))
            }
        })
    }

    fn AddToSelection(&self) -> Result<()> {
        crate::com_guard(|| Err(Error::from(E_NOTIMPL)))
    }

    fn RemoveFromSelection(&self) -> Result<()> {
        crate::com_guard(|| Err(Error::from(E_NOTIMPL)))
    }

    fn IsSelected(&self) -> Result<BOOL> {
        crate::com_guard(|| {
            let highlighted =
                read_snapshot(&self.snapshot).is_some_and(|s| s.highlight == self.index);
            Ok(BOOL::from(highlighted))
        })
    }

    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        crate::com_guard(|| Ok(list_of(self.hwnd, self.snapshot.clone()).into()))
    }
}

/// `WM_GETOBJECT` for the window: returns the list element when UI Automation asks for the root object (C-76).
/// The root provider is made once per window and kept in `root_slot` until the window is torn down, when
/// `CandidateWindow::drop` disconnects it. The provider only reads the thread-safe snapshot, so one object
/// serves every request.
pub fn answer_get_object(
    hwnd: HWND,
    wparam: WPARAM,
    lparam: LPARAM,
    root_slot: &RefCell<Option<IRawElementProviderSimple>>,
    snapshot: &SharedSnapshot,
) -> Option<LRESULT> {
    if lparam.0 as i32 != windows::Win32::UI::Accessibility::UiaRootObjectId {
        return None;
    }
    let root = root_slot
        .borrow_mut()
        .get_or_insert_with(|| list_of(hwnd, snapshot.clone()).into())
        .clone();
    // SAFETY: the window is the one receiving WM_GETOBJECT; the provider is a live COM object.
    Some(unsafe { UiaReturnRawElementProvider(hwnd, wparam, lparam, &root) })
}
