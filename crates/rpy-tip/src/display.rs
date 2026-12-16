//! The display attribute of the inline composition (C-61, C-55): the input attribute, a dotted underline in the
//! host's own text colours. The text service provides it through `ITfDisplayAttributeProvider`, and applies it to
//! the composition range with the `GUID_PROP_ATTRIBUTE` property.

use std::cell::{Cell, RefCell};

use windows::Win32::Foundation::{E_POINTER, S_FALSE};
use windows::Win32::UI::TextServices::{
    IEnumTfDisplayAttributeInfo, IEnumTfDisplayAttributeInfo_Impl, ITfDisplayAttributeInfo,
    ITfDisplayAttributeInfo_Impl, TF_ATTR_INPUT, TF_DISPLAYATTRIBUTE, TF_LS_DOT,
};
use windows::core::{BSTR, GUID, Result, implement};

use crate::com_guard;

/// The attribute's GUID (A.6). It is the GUID the composition property carries.
pub const DISPLAY_ATTRIBUTE_INPUT: GUID = crate::GUID_DISPLAY_ATTRIBUTE_INPUT;

/// The input attribute: a dotted underline, text and background left to the host (`TF_CT_NONE`).
pub fn input_attribute() -> TF_DISPLAYATTRIBUTE {
    TF_DISPLAYATTRIBUTE {
        lsStyle: TF_LS_DOT,
        bAttr: TF_ATTR_INPUT,
        ..Default::default()
    }
}

/// One display attribute info object (`ITfDisplayAttributeInfo`).
#[implement(ITfDisplayAttributeInfo)]
pub struct Info {
    owner_tid: u32,
    attr: RefCell<TF_DISPLAYATTRIBUTE>,
    _alive: crate::register::Alive,
}

apartment_bound!(Info);

impl Info {
    pub fn new() -> Info {
        Info {
            owner_tid: crate::current_thread_id(),
            attr: RefCell::new(input_attribute()),
            _alive: crate::register::Alive::new(),
        }
    }
}

impl ITfDisplayAttributeInfo_Impl for Info_Impl {
    fn GetGUID(&self) -> Result<GUID> {
        com_guard(|| Ok(DISPLAY_ATTRIBUTE_INPUT))
    }

    fn GetDescription(&self) -> Result<BSTR> {
        com_guard(|| Ok(BSTR::from("RustPinyin input")))
    }

    fn GetAttributeInfo(&self, pda: *mut TF_DISPLAYATTRIBUTE) -> Result<()> {
        crate::check_apartment(self.owner_tid)?;
        com_guard(|| {
            if pda.is_null() {
                return Err(windows::core::Error::from(E_POINTER));
            }
            // SAFETY: TSF passes a valid out pointer; the value is copied out.
            unsafe { *pda = *self.attr.borrow() };
            Ok(())
        })
    }

    fn SetAttributeInfo(&self, pda: *const TF_DISPLAYATTRIBUTE) -> Result<()> {
        crate::check_apartment(self.owner_tid)?;
        com_guard(|| {
            if pda.is_null() {
                return Err(windows::core::Error::from(E_POINTER));
            }
            // SAFETY: TSF passes a valid attribute pointer; the value is copied in.
            *self.attr.borrow_mut() = unsafe { *pda };
            Ok(())
        })
    }

    fn Reset(&self) -> Result<()> {
        crate::check_apartment(self.owner_tid)?;
        com_guard(|| {
            *self.attr.borrow_mut() = input_attribute();
            Ok(())
        })
    }
}

/// The enumerator over the provider's attributes. There is one, the input attribute.
#[implement(IEnumTfDisplayAttributeInfo)]
pub struct Enumerator {
    owner_tid: u32,
    next: Cell<usize>,
    _alive: crate::register::Alive,
}

apartment_bound!(Enumerator);

impl Enumerator {
    pub fn new() -> Enumerator {
        Enumerator {
            owner_tid: crate::current_thread_id(),
            next: Cell::new(0),
            _alive: crate::register::Alive::new(),
        }
    }
}

impl Default for Enumerator {
    fn default() -> Self {
        Self::new()
    }
}

impl IEnumTfDisplayAttributeInfo_Impl for Enumerator_Impl {
    fn Clone(&self) -> Result<IEnumTfDisplayAttributeInfo> {
        crate::check_apartment(self.owner_tid)?;
        com_guard(|| {
            let copy = Enumerator {
                owner_tid: crate::current_thread_id(),
                next: Cell::new(self.next.get()),
                _alive: crate::register::Alive::new(),
            };
            Ok(copy.into())
        })
    }

    fn Next(
        &self,
        ulcount: u32,
        rginfo: *mut Option<ITfDisplayAttributeInfo>,
        pcfetched: *mut u32,
    ) -> Result<()> {
        crate::check_apartment(self.owner_tid)?;
        com_guard(|| {
            if ulcount > 0 && rginfo.is_null() {
                return Err(windows::core::Error::from(E_POINTER));
            }
            if ulcount > 1 && pcfetched.is_null() {
                return Err(windows::core::Error::from(E_POINTER));
            }
            let mut fetched = 0u32;
            if ulcount >= 1 && self.next.get() == 0 {
                let info: ITfDisplayAttributeInfo = Info::new().into();
                // SAFETY: `rginfo` is non-null and TSF provides room for `ulcount` (>= 1) interface pointers.
                unsafe { *rginfo = Some(info) };
                self.next.set(1);
                fetched = 1;
            }
            if !pcfetched.is_null() {
                // SAFETY: TSF passes a valid out pointer for the count.
                unsafe { *pcfetched = fetched };
            }
            if fetched < ulcount {
                Err(windows::core::Error::from(S_FALSE))
            } else {
                Ok(())
            }
        })
    }

    fn Reset(&self) -> Result<()> {
        crate::check_apartment(self.owner_tid)?;
        com_guard(|| {
            self.next.set(0);
            Ok(())
        })
    }

    fn Skip(&self, ulcount: u32) -> Result<()> {
        crate::check_apartment(self.owner_tid)?;
        com_guard(|| {
            let after = self.next.get().saturating_add(ulcount as usize);
            self.next.set(after.min(1));
            Ok(())
        })
    }
}
