//! C-67: the UI-element object for the candidate list. The text service hands it to `ITfUIElementMgr`, and the host
//! reads the list through it when the host draws the candidates itself. The object reads only the model the text
//! service last published (a shared snapshot), so host calls never touch the session state.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use windows::Win32::Foundation::{E_INVALIDARG, E_NOTIMPL};
use windows::Win32::UI::TextServices::{
    ITfCandidateListUIElement, ITfCandidateListUIElement_Impl, ITfDocumentMgr, ITfUIElement,
    ITfUIElement_Impl, TF_CLUIE_COUNT, TF_CLUIE_CURRENTPAGE, TF_CLUIE_PAGEINDEX,
    TF_CLUIE_SELECTION, TF_CLUIE_STRING,
};
use windows::core::{BOOL, BSTR, Error, GUID, Result, implement};

use crate::layout::Model;

/// The element's GUID (C-67). It is fixed for the lifetime of this build.
pub const CANDIDATE_LIST_GUID: GUID = GUID::from_u128(0x6f2c9b1e_4d3a_4f70_9c18_2b5e8a7d0f41);

/// The candidate list as the host sees it: one page of candidates, the highlight and the paging state.
#[implement(ITfCandidateListUIElement, ITfUIElement)]
pub struct CandidateList {
    /// Owning OS thread ID checked on every COM method (SEC-13).
    pub owner_tid: u32,
    /// The model the text service last published (shared with the session, which updates it).
    pub model: Rc<RefCell<Model>>,
    /// Whether the host has the list on screen (ITfUIElement::Show, IsShown).
    pub shown: Cell<bool>,
    /// Counts the element for `DllCanUnloadNow` while the UI-element manager or the host holds it (fix_note.md §3.4).
    pub _alive: crate::register::Alive,
}

apartment_bound!(CandidateList);

impl ITfCandidateListUIElement_Impl for CandidateList_Impl {
    fn GetUpdatedFlags(&self) -> Result<u32> {
        crate::com_guard(|| {
            // Every field may have changed since the last update, so all of them are reported as updated.
            Ok(TF_CLUIE_COUNT
                | TF_CLUIE_SELECTION
                | TF_CLUIE_STRING
                | TF_CLUIE_PAGEINDEX
                | TF_CLUIE_CURRENTPAGE)
        })
    }

    fn GetDocumentMgr(&self) -> Result<ITfDocumentMgr> {
        crate::com_guard(|| {
            // The list is not tied to a document manager; hosts that ask get "not implemented".
            Err(Error::from(E_NOTIMPL))
        })
    }

    fn GetCount(&self) -> Result<u32> {
        crate::check_apartment(self.owner_tid)?;
        crate::com_guard(|| Ok(self.model.borrow().items.len() as u32))
    }

    fn GetSelection(&self) -> Result<u32> {
        crate::check_apartment(self.owner_tid)?;
        crate::com_guard(|| Ok(self.model.borrow().highlighted as u32))
    }

    fn GetString(&self, uindex: u32) -> Result<BSTR> {
        crate::check_apartment(self.owner_tid)?;
        crate::com_guard(|| {
            let model = self.model.borrow();
            model
                .items
                .get(uindex as usize)
                .map(|item| BSTR::from(item.text.as_str()))
                .ok_or_else(|| Error::from(E_INVALIDARG))
        })
    }

    fn GetPageIndex(&self, pindex: *mut u32, count: u32, pupagecnt: *mut u32) -> Result<()> {
        crate::com_guard(|| {
            // The list is one page (C-12), which starts at candidate 0.
            // SAFETY: the host passes out pointers it owns for the duration of the call; each is checked for null.
            unsafe {
                if !pupagecnt.is_null() {
                    *pupagecnt = 1;
                }
                if !pindex.is_null() && count >= 1 {
                    *pindex = 0;
                }
            }
            Ok(())
        })
    }

    fn GetCurrentPage(&self) -> Result<u32> {
        crate::com_guard(|| Ok(0))
    }

    fn SetPageIndex(&self, _pindex: *const u32, _count: u32) -> Result<()> {
        crate::com_guard(|| {
            // The host cannot move the page: the TIP owns paging (C-12), so the request is accepted and ignored.
            Ok(())
        })
    }
}

impl ITfUIElement_Impl for CandidateList_Impl {
    fn GetDescription(&self) -> Result<BSTR> {
        crate::com_guard(|| Ok(BSTR::from("RustPinyin candidate list")))
    }

    fn GetGUID(&self) -> Result<GUID> {
        crate::com_guard(|| Ok(CANDIDATE_LIST_GUID))
    }

    fn Show(&self, bshow: BOOL) -> Result<()> {
        crate::check_apartment(self.owner_tid)?;
        crate::com_guard(|| {
            self.shown.set(bshow.as_bool());
            Ok(())
        })
    }

    fn IsShown(&self) -> Result<BOOL> {
        crate::check_apartment(self.owner_tid)?;
        crate::com_guard(|| Ok(BOOL::from(self.shown.get())))
    }
}
