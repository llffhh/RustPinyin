//! Edit sessions (C-61, C-72): every read and write of the host document happens inside a session that TSF
//! grants. Sessions run synchronously, so a key handler sees its own writes straight away.

use std::cell::RefCell;
use std::mem::ManuallyDrop;

use rpy_core::RectPx;
use windows::Win32::Foundation::{E_FAIL, HWND, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows::Win32::UI::TextServices::{
    ITfContext, ITfContextView, ITfEditSession, ITfEditSession_Impl, ITfRange, TF_AE_NONE,
    TF_ANCHOR_END, TF_CONTEXT_EDIT_CONTEXT_FLAGS, TF_DEFAULT_SELECTION, TF_ES_READ,
    TF_ES_READWRITE, TF_ES_SYNC, TF_SELECTION, TF_SELECTIONSTYLE,
};
use windows::core::{BOOL, Error, Result, implement};

/// The work a session performs with its edit cookie.
pub type EditFn = Box<dyn FnOnce(u32) -> Result<()>>;

/// A one-shot `ITfEditSession` that runs a closure with the cookie TSF grants.
#[implement(ITfEditSession)]
pub struct EditSession {
    owner_tid: u32,
    f: RefCell<Option<EditFn>>,
    _alive: crate::register::Alive,
}

apartment_bound!(EditSession);

impl ITfEditSession_Impl for EditSession_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        crate::check_apartment(self.owner_tid)?;
        crate::com_guard(|| {
            // A session runs once; a second call finds nothing to do.
            let f = self.f.borrow_mut().take();
            match f {
                Some(f) => f(ec),
                None => Ok(()),
            }
        })
    }
}

fn flags(read_only: bool) -> TF_CONTEXT_EDIT_CONTEXT_FLAGS {
    if read_only {
        TF_CONTEXT_EDIT_CONTEXT_FLAGS(TF_ES_SYNC.0 | TF_ES_READ.0)
    } else {
        TF_CONTEXT_EDIT_CONTEXT_FLAGS(TF_ES_SYNC.0 | TF_ES_READWRITE.0)
    }
}

/// Runs `f` in a synchronous session on `ctx`. Returns the failing HRESULT when the host refuses the session
/// (E-26) or when `f` fails.
pub fn run(
    ctx: &ITfContext,
    tid: u32,
    read_only: bool,
    f: impl FnOnce(u32) -> Result<()> + 'static,
) -> Result<()> {
    let session: ITfEditSession = EditSession {
        owner_tid: crate::current_thread_id(),
        f: RefCell::new(Some(Box::new(f))),
        _alive: crate::register::Alive::new(),
    }
    .into();
    // SAFETY: the session object stays alive for the call; TSF calls DoEditSession before RequestEditSession
    // returns (TF_ES_SYNC).
    let hr = unsafe { ctx.RequestEditSession(tid, &session, flags(read_only)) }?;
    hr.ok()
}

fn empty_selection() -> TF_SELECTION {
    TF_SELECTION {
        range: ManuallyDrop::new(None),
        style: TF_SELECTIONSTYLE {
            ase: TF_AE_NONE,
            fInterimChar: BOOL(0),
        },
    }
}

/// The current selection as a range, or E-26's failing HRESULT when there is none.
pub fn selection(ctx: &ITfContext, ec: u32) -> Result<ITfRange> {
    let mut sel = [empty_selection()];
    let mut fetched = 0u32;
    // SAFETY: the buffer holds one selection; the returned range is taken out below.
    unsafe { ctx.GetSelection(ec, TF_DEFAULT_SELECTION, &mut sel, &mut fetched)? };
    if fetched == 0 {
        return Err(Error::from(E_FAIL));
    }
    // SAFETY: GetSelection filled the range; taking it moves ownership to us.
    let range = unsafe { ManuallyDrop::take(&mut sel[0].range) };
    range.ok_or_else(|| Error::from(E_FAIL))
}

/// Moves the caret to the end of `range` and makes that the selection.
pub fn select_end_of(ctx: &ITfContext, ec: u32, range: &ITfRange) -> Result<()> {
    // SAFETY: the range belongs to the session `ec`.
    unsafe { range.Collapse(ec, TF_ANCHOR_END)? };
    let mut sel = [TF_SELECTION {
        range: ManuallyDrop::new(Some(range.clone())),
        style: TF_SELECTIONSTYLE {
            ase: TF_AE_NONE,
            fInterimChar: BOOL(0),
        },
    }];
    // SAFETY: one selection entry; the extra reference held by `sel` is released below.
    let result = unsafe { ctx.SetSelection(ec, &sel) };
    // SAFETY: `sel[0].range` was filled above and is released exactly once.
    unsafe { ManuallyDrop::drop(&mut sel[0].range) };
    result
}

/// Inserts `text` at the selection and moves the caret after it (C-61 commit without a composition).
pub fn insert_at_selection(ctx: &ITfContext, ec: u32, text: &str) -> Result<()> {
    let range = selection(ctx, ec)?;
    let wide: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: the range and buffer are valid for the session.
    unsafe { range.SetText(ec, 0, &wide)? };
    select_end_of(ctx, ec, &range)
}

/// Replaces the text of `range` (C-61 inline composition text).
pub fn set_range_text(range: &ITfRange, ec: u32, text: &str) -> Result<()> {
    let wide: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: the range and buffer are valid for the session.
    unsafe { range.SetText(ec, 0, &wide) }
}

/// The screen rectangle of `range` as the host reports it (C-72), or None when the host gives no usable rect.
pub fn range_rect(view: &ITfContextView, ec: u32, range: &ITfRange) -> Option<RectPx> {
    let mut rect = RECT::default();
    let mut clipped = BOOL(0);
    // SAFETY: the out pointers refer to locals that live for the call.
    unsafe { view.GetTextExt(ec, range, &mut rect, &mut clipped) }.ok()?;
    Some(RectPx {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    })
}

/// The owner window for the candidate window (C-70): the view's window, or the focus window when that fails
/// or is null.
pub fn owner_window(view: Option<&ITfContextView>) -> HWND {
    if let Some(v) = view {
        // SAFETY: a plain query on a live view.
        if let Ok(hwnd) = unsafe { v.GetWnd() }
            && !hwnd.0.is_null()
        {
            return hwnd;
        }
    }
    // SAFETY: GetFocus has no preconditions.
    unsafe { GetFocus() }
}
