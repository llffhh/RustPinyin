//! The candidate window (C-70 to C-75, C-77, C-78): one layered, non-activating, top-most popup row. The row is drawn
//! by `render` with Direct2D and DirectWrite and presented with `UpdateLayeredWindow` (design B.1). The window is
//! created only while candidates exist (C-71), and it never takes focus or activation.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use rpy_core::{CaretSource, RectPx, SizePx, Style, place_candidate_window, resolve_caret};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MonitorFromRect,
};
use windows::Win32::UI::Accessibility::{
    IRawElementProviderSimple, NotifyWinEvent, UIA_MenuClosedEventId, UIA_MenuOpenedEventId,
    UiaDisconnectProvider, UiaReturnRawElementProvider,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor,
    GetDpiForWindow, MDT_EFFECTIVE_DPI, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DestroyWindow, EVENT_OBJECT_IME_CHANGE,
    EVENT_OBJECT_IME_HIDE, EVENT_OBJECT_IME_SHOW, GWLP_USERDATA, GetClientRect, GetWindowLongPtrW,
    HWND_TOPMOST, IsWindow, PostMessageW, RegisterClassExW, SW_HIDE, SWP_NOACTIVATE,
    SWP_SHOWWINDOW, SetWindowLongPtrW, SetWindowPos, ShowWindow, UnregisterClassW, WM_APP,
    WM_DESTROY, WM_GETOBJECT, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEWHEEL, WM_NCCREATE,
    WM_NCDESTROY, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};
use windows::core::{BOOL, PCWSTR};

use crate::layout::{Model, RowMetrics, Span, layout_row};
use crate::render::Renderer;

/// What a click or wheel tick asks for (C-75).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Click {
    Candidate(usize),
    Prev,
    Next,
}

/// OBJID_CLIENT, the object id WinEvents use for a window's client area.
const OBJID_CLIENT: i32 = -4;
/// The IME WinEvents (C-77).
const EVENT_IME_SHOW: u32 = EVENT_OBJECT_IME_SHOW;
const EVENT_IME_HIDE: u32 = EVENT_OBJECT_IME_HIDE;
const EVENT_IME_CHANGE: u32 = EVENT_OBJECT_IME_CHANGE;
/// The gap between the caret and the window, in DIPs (C-72).
const GAP_DIP: i32 = 2;
/// Per-candidate highlight padding, in DIPs.
const HIGHLIGHT_PAD_DIP: f32 = 4.0;
/// Width of one paging arrow, in DIPs.
const ARROW_W_DIP: f32 = 12.0;
/// MA_NOACTIVATE.
const MA_NOACTIVATE: isize = 3;
/// Custom STA message posted by UIA `ISelectionItemProvider::Select` to commit a candidate safely (F-01).
const WM_RPY_SELECT_CANDIDATE: u32 = WM_APP + 1;
const WINDOW_CLASS: &str = "RustPinyin.CandidateWindow";

/// The window's state, shared with the window procedure via reference-counted `Rc<Shared>` so re-entrant
/// deactivation during a click callback can never free `Shared` while `wnd_proc` is still on the stack (F-02).
struct Shared {
    painted: RefCell<Option<Painted>>,
    on_click: RefCell<Option<ClickHandler>>,
    /// The UI Automation root provider this window handed out, if any. Kept so that teardown can disconnect it
    /// (C-76, fix_note.md §4 item 3).
    uia_root: RefCell<Option<IRawElementProviderSimple>>,
    /// Thread-safe snapshot read by UIA providers (F-01).
    uia_snapshot: Arc<Mutex<Option<UiaSnapshot>>>,
    /// Set to true in `WM_NCDESTROY` so `CandidateWindow` detects owner-triggered destruction (F-03).
    destroyed: Cell<bool>,
}

/// The mouse-click callback installed by the text service (ref-counted so the RefCell borrow is dropped
/// before invoking the callback, F-02).
type ClickHandler = Rc<dyn Fn(Click)>;

/// Everything the paint and hit-test code needs, computed when the window is shown. Sizes are physical pixels.
#[derive(Clone)]
pub(crate) struct Painted {
    pub(crate) model: Model,
    pub(crate) style: Style,
    pub(crate) dpi: u32,
    pub(crate) width: i32,
    pub(crate) height: i32,
    /// The height of one text line (about 1.5 em).
    pub(crate) line_h: i32,
    /// The highlight padding around a candidate.
    pub(crate) pad: i32,
    /// The gap between a candidate's label and its text.
    pub(crate) label_gap: i32,
    /// The measured `(label, text)` widths of each candidate on the page.
    pub(crate) widths: Vec<(i32, i32)>,
    pub(crate) spans: Vec<Span>,
    pub(crate) hits: Vec<(RECT, Click)>,
    /// The paging arrows: x position and whether it is the next arrow.
    pub(crate) arrows: Vec<(i32, bool)>,
}

/// The candidate window owned by a text service instance.
pub struct CandidateWindow {
    hwnd: Option<HWND>,
    owner: Option<HWND>,
    shared: Rc<Shared>,
    visible: bool,
    /// The Direct2D and DirectWrite resources. Dropped after a failed call, so the next attempt recreates them
    /// (C-78).
    renderer: Option<Renderer>,
}

/// Dip to pixel conversion for the monitor DPI.
fn px(dip: f32, dpi: u32) -> i32 {
    (dip * dpi as f32 / 96.0).round() as i32
}

/// The line height for a style's point size at a DPI (about 1.5 times the em size).
fn text_height(style: &Style, dpi: u32) -> i32 {
    (style.font_size_pt * dpi as f32 / 72.0 * 1.5).round() as i32
}

/// UTF-16 with a terminating NUL, as the Win32 string parameters require. Without the NUL, the system reads past
/// the buffer for the class name, so registration and creation can use different names (fix_note.md §11). The class
/// name itself is the compile-time static `CLASS_NAME`; this runtime form is used by the unit tests only.
#[cfg(test)]
fn wide(s: &str) -> Vec<u16> {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    v
}

/// Computes the full paint plan for a model from its measured widths: spans, height, hit rectangles and arrow
/// positions (C-74). Pure, so the geometry is testable without a window.
pub(crate) fn plan(model: Model, style: Style, dpi: u32, widths: Vec<(i32, i32)>) -> Painted {
    let m = RowMetrics {
        pad_h: px(style.padding_h_dip, dpi),
        spacing: px(style.candidate_spacing_dip, dpi),
        label_gap: px(style.label_gap_dip, dpi),
        arrow_w: px(ARROW_W_DIP, dpi),
    };
    let (spans, width) = layout_row(&widths, m, model.has_prev, model.has_next);
    let line_h = text_height(&style, dpi);
    let height = line_h + 2 * px(style.padding_v_dip, dpi);
    let pad_pix = px(HIGHLIGHT_PAD_DIP, dpi);
    let mut hits: Vec<(RECT, Click)> = spans
        .iter()
        .enumerate()
        .map(|(i, s)| {
            (
                RECT {
                    left: s.left - pad_pix,
                    top: 0,
                    right: s.right + pad_pix,
                    bottom: height,
                },
                Click::Candidate(i),
            )
        })
        .collect();
    let mut arrows = Vec::new();
    let mut ax = spans.last().map_or(m.pad_h, |s| s.right + m.spacing);
    if model.has_prev {
        arrows.push((ax, false));
        hits.push((
            RECT {
                left: ax,
                top: 0,
                right: ax + m.arrow_w,
                bottom: height,
            },
            Click::Prev,
        ));
        ax += m.arrow_w;
    }
    if model.has_next {
        arrows.push((ax, true));
        hits.push((
            RECT {
                left: ax,
                top: 0,
                right: ax + m.arrow_w,
                bottom: height,
            },
            Click::Next,
        ));
    }
    Painted {
        model,
        style,
        dpi,
        width,
        height,
        line_h,
        pad: pad_pix,
        label_gap: m.label_gap,
        widths,
        spans,
        hits,
        arrows,
    }
}

fn to_rectpx(r: RECT) -> RectPx {
    RectPx {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

unsafe extern "system" fn monitor_proc(
    _m: HMONITOR,
    _dc: HDC,
    rect: *mut RECT,
    lp: LPARAM,
) -> BOOL {
    contain(
        || {
            if rect.is_null() || lp.0 == 0 {
                return BOOL(1);
            }
            // SAFETY: `lp` is the non-null address of a Vec<RECT> kept alive by `monitor_rects`,
            // and `rect` is non-null.
            unsafe {
                let out = &mut *(lp.0 as *mut Vec<RECT>);
                out.push(*rect);
            }
            BOOL(1)
        },
        || BOOL(0),
    )
}

fn monitor_rects() -> Vec<RectPx> {
    let mut rects: Vec<RECT> = Vec::new();
    // SAFETY: the callback only runs during this call, while `rects` is alive.
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(monitor_proc),
            LPARAM(&mut rects as *mut _ as isize),
        );
    }
    rects.into_iter().map(to_rectpx).collect()
}

fn work_area_of(caret: RectPx) -> RectPx {
    let r = RECT {
        left: caret.left,
        top: caret.top,
        right: caret.right,
        bottom: caret.bottom,
    };
    // SAFETY: `r` is a valid rect for the call; the monitor info struct has its size set.
    unsafe {
        let mon = MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(mon, &mut info).as_bool() {
            to_rectpx(info.rcWork)
        } else {
            caret
        }
    }
}

/// C-73: prefers the per-monitor-v2 window's own DPI (`GetDpiForWindow`) so DPI-unaware hosts do not
/// virtualize it to 96 DPI (F-19); falls back to `GetDpiForMonitor`, and then to 96.
fn dpi_for(hwnd: HWND, caret: RectPx) -> u32 {
    // SAFETY: plain DPI query on our per-monitor-v2 candidate window.
    let win_dpi = unsafe { GetDpiForWindow(hwnd) };
    if win_dpi != 0 {
        return win_dpi;
    }
    let r = RECT {
        left: caret.left,
        top: caret.top,
        right: caret.right,
        bottom: caret.bottom,
    };
    // SAFETY: the rect and the out pointers are locals for the calls.
    unsafe {
        let mon = MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST);
        let (mut x, mut y) = (0u32, 0u32);
        if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut x, &mut y).is_ok() && x != 0 {
            return x;
        }
    }
    96
}

/// Hit-tests a client point against the painted rectangles.
fn hit(painted: &Painted, x: i32, y: i32) -> Option<Click> {
    painted
        .hits
        .iter()
        .find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
        .map(|(_, c)| *c)
}

fn signed_low(v: isize) -> i32 {
    (v & 0xFFFF) as i16 as i32
}

fn signed_high(v: isize) -> i32 {
    ((v >> 16) & 0xFFFF) as i16 as i32
}

/// C-68: runs `f` under `catch_unwind`. A panic gives `on_panic` instead. An unwind out of an `extern "system"`
/// procedure aborts the host process, so nothing may unwind across the window procedure.
fn contain<T>(f: impl FnOnce() -> T, on_panic: impl FnOnce() -> T) -> T {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(v) => v,
        Err(_) => on_panic(),
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    contain(
        // SAFETY: the arguments are the ones the system passed to this procedure.
        || unsafe { handle_message(hwnd, msg, wp, lp) },
        // SAFETY: forwards the unchanged arguments to the default procedure.
        || unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    )
}

/// One window message. `wnd_proc` runs it under `contain`.
///
/// # Safety
/// `hwnd`, `wp` and `lp` must be the arguments the system passed to the window procedure.
unsafe fn handle_message(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCCREATE => {
            // SEC-05: reject null lParam or synthetic re-init when GWLP_USERDATA is already populated.
            if lp.0 == 0 {
                return LRESULT(0);
            }
            // SAFETY: queries the existing window user data pointer for `hwnd`.
            if unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } != 0 {
                return LRESULT(0);
            }
            // SAFETY: for system-sent WM_NCCREATE, lParam points to the CREATESTRUCTW that CreateWindowExW built,
            // and its lpCreateParams is the `Rc::into_raw` pointer passed by `CandidateWindow::create`, balanced
            // in `WM_NCDESTROY`.
            unsafe {
                let cs = &*(lp.0 as *const CREATESTRUCTW);
                if cs.lpCreateParams.is_null() {
                    return LRESULT(0);
                }
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
            }
            // The window counts from here until WM_NCDESTROY. The system sends WM_NCDESTROY once for every window
            // whose WM_NCCREATE returned TRUE, even when creation fails later, so the count always balances.
            WINDOWS.fetch_add(1, Ordering::SeqCst);
            LRESULT(1)
        }
        WM_NCDESTROY => {
            // SAFETY: reclaims the `Rc<Shared>` stored in `WM_NCCREATE` and clears `GWLP_USERDATA`.
            let ptr = unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) } as *const Shared;
            if !ptr.is_null() {
                // SAFETY: `ptr` came from `Rc::into_raw` in `create` and is reclaimed exactly once here.
                let shared = unsafe { Rc::from_raw(ptr) };
                shared.destroyed.set(true);
                *shared
                    .uia_snapshot
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = None;
                // SEC-05: only decrement `WINDOWS` when a live `Shared` pointer was actually reclaimed.
                let _ =
                    WINDOWS.try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1));
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            // UI Automation drops every provider it holds for this window (fix_note.md §4 item 3, the Microsoft
            // guidance for a window that hosts a provider). A null provider with zero arguments releases them.
            // SAFETY: the window handle and zero arguments with no provider; UIA reads them and keeps no pointer.
            let _ = unsafe {
                UiaReturnRawElementProvider(
                    hwnd,
                    WPARAM(0),
                    LPARAM(0),
                    None::<&IRawElementProviderSimple>,
                )
            };
            // SAFETY: forwards the unchanged arguments to the default procedure.
            unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE),
        WM_LBUTTONUP => {
            let (x, y) = (signed_low(lp.0), signed_high(lp.0));
            // SAFETY: clones the `Rc<Shared>` so it stays alive even if the click handler destroys the window.
            if let Some(shared) = unsafe { shared_clone(hwnd) } {
                dispatch_click(&shared, x, y);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = signed_high(wp.0 as isize);
            // SAFETY: see WM_LBUTTONUP.
            if let Some(shared) = unsafe { shared_clone(hwnd) } {
                let click = if delta > 0 { Click::Prev } else { Click::Next };
                fire(&shared, click);
            }
            LRESULT(0)
        }
        WM_RPY_SELECT_CANDIDATE => {
            // SAFETY: see WM_LBUTTONUP.
            if let Some(shared) = unsafe { shared_clone(hwnd) } {
                fire(&shared, Click::Candidate(wp.0));
            }
            LRESULT(0)
        }
        WM_GETOBJECT => {
            // SAFETY: see WM_LBUTTONUP.
            let answer = unsafe { shared_clone(hwnd) }.and_then(|shared| {
                crate::uia::answer_get_object(hwnd, wp, lp, &shared.uia_root, &shared.uia_snapshot)
            });
            match answer {
                Some(r) => r,
                // SAFETY: forwards the unchanged arguments to the default procedure.
                None => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
            }
        }
        // SAFETY: forwards the unchanged arguments to the default procedure. The contents are presented with
        // UpdateLayeredWindow, so no WM_PAINT drawing happens here.
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

/// Clones the `Rc<Shared>` behind the window on the STA UI thread, or None before WM_NCCREATE or after
/// WM_NCDESTROY. Holding a cloned `Rc` keeps `Shared` alive across re-entrant callbacks (F-02).
///
/// # Safety
/// `hwnd` must be a window created by `CandidateWindow` on the current STA thread.
unsafe fn shared_clone(hwnd: HWND) -> Option<Rc<Shared>> {
    // SAFETY: `GWLP_USERDATA` is either 0 or an `Rc::into_raw` pointer alive until `WM_NCDESTROY`.
    let p = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const Shared;
    if p.is_null() {
        return None;
    }
    // SAFETY: increment the strong count without taking ownership of the window's reference.
    unsafe {
        Rc::increment_strong_count(p);
        Some(Rc::from_raw(p))
    }
}

fn dispatch_click(shared: &Shared, x: i32, y: i32) {
    let click = shared
        .painted
        .try_borrow()
        .ok()
        .and_then(|p| p.as_ref().and_then(|p| hit(p, x, y)));
    if let Some(c) = click {
        fire(shared, c);
    }
}

/// C-76: the state the UI Automation provider reports, read from the window. None when the window is gone or
/// nothing has been painted. Items are listed only while the window is visible.
#[derive(Clone)]
pub struct UiaSnapshot {
    /// The displayed text and the screen rectangle of each candidate on the page.
    pub items: Vec<(String, RectPx)>,
    /// The highlighted index on the page.
    pub highlight: usize,
    /// The window's screen rectangle.
    pub bounds: RectPx,
}

/// Builds a screen-space UIA snapshot from `painted` and `(x, y)` (C-76, F-01).
fn build_uia_snapshot(x: i32, y: i32, painted: &Painted) -> UiaSnapshot {
    let items = painted
        .model
        .items
        .iter()
        .zip(&painted.spans)
        .map(|(it, span)| {
            (
                it.text.clone(),
                RectPx {
                    left: x + span.left,
                    top: y,
                    right: x + span.right,
                    bottom: y + painted.height,
                },
            )
        })
        .collect();
    UiaSnapshot {
        items,
        highlight: painted.model.highlighted,
        bounds: RectPx {
            left: x,
            top: y,
            right: x + painted.width,
            bottom: y + painted.height,
        },
    }
}

/// C-75 and C-76: posts a selection message to the candidate window's STA UI thread (F-01). False when the
/// window is gone.
pub fn select_candidate(hwnd: HWND, index: usize) -> bool {
    // SAFETY: plain validity check and async post to the window's STA thread.
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() {
            return false;
        }
        PostMessageW(
            Some(hwnd),
            WM_RPY_SELECT_CANDIDATE,
            WPARAM(index),
            LPARAM(0),
        )
        .is_ok()
    }
}

fn fire(shared: &Shared, click: Click) {
    // Clone the `Rc` and drop the `RefCell` borrow BEFORE invoking the callback so re-entrant teardown or
    // handler replacement cannot panic or UAF (F-02).
    let handler = match shared.on_click.try_borrow() {
        Ok(h) => h.clone(),
        Err(_) => return,
    };
    if let Some(f) = handler {
        f(click);
    }
}

/// The number of UTF-16 units of the class name, with its terminating NUL.
const CLASS_NAME_UNITS: usize = WINDOW_CLASS.len() + 1;

/// The class name as NUL-terminated UTF-16, encoded at compile time (the name is ASCII). It is a static, not a lazily
/// built value: `DllMain` reads it under the loader lock, where the DLL must not allocate or load other modules.
const fn class_name_units(s: &str) -> [u16; CLASS_NAME_UNITS] {
    let bytes = s.as_bytes();
    let mut out = [0u16; CLASS_NAME_UNITS];
    let mut i = 0;
    while i < bytes.len() {
        assert!(bytes[i] < 0x80, "the class name is ASCII");
        out[i] = bytes[i] as u16;
        i += 1;
    }
    out
}

static CLASS_NAME: [u16; CLASS_NAME_UNITS] = class_name_units(WINDOW_CLASS);
/// Serialises registration and removal of the class: several threads of one host may create windows.
static CLASS_LOCK: Mutex<()> = Mutex::new(());
/// True once this load of the DLL has registered the class. Each load starts false, so a reload registers again
/// (fix_note.md §3.2). A failed attempt leaves it false, and the next attempt tries again (fix_note.md §4 item 4).
static CLASS_OK: AtomicBool = AtomicBool::new(false);
/// Candidate windows of this DLL that exist (fix_note.md §4 item 3). Counted at WM_NCCREATE, uncounted at
/// WM_NCDESTROY, so a window that cannot be destroyed keeps the DLL loaded.
static WINDOWS: AtomicUsize = AtomicUsize::new(0);

/// Serialises the unit tests that register, remove or show the window class: the class is per process, and the
/// tests run on parallel threads.
#[cfg(test)]
pub(crate) static CLASS_TESTS: Mutex<()> = Mutex::new(());

/// The number of candidate windows of this DLL that exist, for `DllCanUnloadNow`.
pub fn windows_alive() -> usize {
    WINDOWS.load(Ordering::SeqCst)
}

fn lock_class() -> MutexGuard<'static, ()> {
    CLASS_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Registers the window class for this load of the DLL, unless this load has registered it already. The class has
/// no shadow style: the shadow is drawn in the row itself (C-41), because the contents are per-pixel alpha.
fn register_class() -> bool {
    let _lock = lock_class();
    if CLASS_OK.load(Ordering::SeqCst) {
        return true;
    }
    let hinst: HINSTANCE = crate::register::module_handle().into();
    // A class of this name that is still registered for this module handle was left by an earlier load at the same
    // base address, and its window procedure lies in an image that is gone (fix_note.md §3.1, §3.2). Remove it
    // first. This fails harmlessly when there is no such class.
    // SAFETY: the class name is a static NUL-terminated string; the module handle is this DLL's.
    let _ = unsafe { UnregisterClassW(PCWSTR(CLASS_NAME.as_ptr()), Some(hinst)) };
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(wnd_proc),
        hInstance: hinst,
        lpszClassName: PCWSTR(CLASS_NAME.as_ptr()),
        ..Default::default()
    };
    // SAFETY: the class name and procedure live for the program; the module handle is this DLL's.
    let atom = unsafe { RegisterClassExW(&wc) };
    CLASS_OK.store(atom != 0, Ordering::SeqCst);
    atom != 0
}

/// Removes the window class of this DLL image when called outside `DllMain` (never under the OS Loader Lock, SEC-04).
pub(crate) fn unregister_class(hinst: HINSTANCE) {
    let _lock = lock_class();
    if windows_alive() > 0 || !CLASS_OK.load(Ordering::SeqCst) {
        return;
    }
    CLASS_OK.store(false, Ordering::SeqCst);
    // SAFETY: the class name is a static NUL-terminated string; `hinst` is this DLL's module handle.
    let _ = unsafe { UnregisterClassW(PCWSTR(CLASS_NAME.as_ptr()), Some(hinst)) };
}

/// RAII guard restoring the thread DPI awareness context even on panic (F-19, INV-15).
struct DpiGuard(DPI_AWARENESS_CONTEXT);

impl Drop for DpiGuard {
    fn drop(&mut self) {
        // SAFETY: restores the context returned by `SetThreadDpiAwarenessContext`.
        unsafe {
            SetThreadDpiAwarenessContext(self.0);
        }
    }
}

fn new_shared(on_click: Option<ClickHandler>) -> Rc<Shared> {
    Rc::new(Shared {
        painted: RefCell::new(None),
        on_click: RefCell::new(on_click),
        uia_root: RefCell::new(None),
        uia_snapshot: Arc::new(Mutex::new(None)),
        destroyed: Cell::new(false),
    })
}

impl CandidateWindow {
    pub fn new() -> CandidateWindow {
        CandidateWindow {
            hwnd: None,
            owner: None,
            shared: new_shared(None),
            visible: false,
            renderer: None,
        }
    }

    /// Sets the handler that receives clicks and wheel ticks (C-75).
    pub fn set_click_handler(&mut self, f: Rc<dyn Fn(Click)>) {
        *self.shared.on_click.borrow_mut() = Some(f);
    }

    /// The window this object owns, once it has created one. The test seam reads it.
    #[cfg(feature = "test-seam")]
    pub fn window_handle(&self) -> Option<HWND> {
        self.hwnd
    }

    fn is_live(&self, hwnd: HWND) -> bool {
        // SAFETY: plain validity check on the handle.
        !self.shared.destroyed.get() && unsafe { IsWindow(Some(hwnd)).as_bool() }
    }

    fn destroy_current(&mut self) {
        if let Some(hwnd) = self.hwnd.take() {
            let root = self.shared.uia_root.borrow_mut().take();
            if let Some(root) = root {
                // SAFETY: `root` is a live provider this window handed out; disconnecting it is a UIA system call.
                let _ = unsafe { UiaDisconnectProvider(&root) };
            }
            *self
                .shared
                .uia_snapshot
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = None;
            if self.is_live(hwnd) {
                // SAFETY: destroys the live window this object created; WM_NCDESTROY reclaims `Shared`.
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
            }
        }
        self.owner = None;
        self.visible = false;
    }

    fn create(&mut self, owner: HWND) -> Option<HWND> {
        if !register_class() {
            return None;
        }
        // Start with a fresh `Shared` preserving the click handler so `destroyed` starts false.
        let click = self.shared.on_click.borrow().clone();
        self.shared = new_shared(click);
        let raw_shared = Rc::into_raw(self.shared.clone());
        // C-73: the window is created under the per-monitor-v2 context of this thread; the RAII guard
        // restores the previous context even on panic (INV-15, F-19).
        // SAFETY: the context switch is paired with `DpiGuard::drop`.
        let _dpi_guard = DpiGuard(unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
        });
        // SAFETY: the class is registered; `raw_shared` is stored in `WM_NCCREATE` and reclaimed in `WM_NCDESTROY`.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
                PCWSTR(CLASS_NAME.as_ptr()),
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                if owner.0.is_null() { None } else { Some(owner) },
                None,
                Some(crate::register::module_handle().into()),
                Some(raw_shared as *const std::ffi::c_void),
            )
        };
        match hwnd {
            Ok(h) => {
                self.owner = Some(owner);
                Some(h)
            }
            Err(_) => {
                // If WM_NCCREATE never ran (so WM_NCDESTROY did not reclaim `raw_shared`), reclaim it here.
                if !self.shared.destroyed.get() {
                    // SAFETY: `raw_shared` was created by `Rc::into_raw` above and not reclaimed by `WM_NCDESTROY`.
                    unsafe {
                        let _ = Rc::from_raw(raw_shared);
                    }
                }
                None
            }
        }
    }

    /// Runs a drawing or measuring call with the renderer. A failed call drops the Direct2D and DirectWrite
    /// resources and tries once more with new ones (C-78). None when the second attempt fails too, which is E-25.
    fn render_op<T>(
        &mut self,
        mut op: impl FnMut(&mut Renderer) -> windows::core::Result<T>,
    ) -> Option<T> {
        for _attempt in 0..2 {
            if self.renderer.is_none() {
                self.renderer = Renderer::new().ok();
            }
            let renderer = self.renderer.as_mut()?;
            match op(renderer) {
                Ok(v) => return Some(v),
                Err(_) => self.renderer = None,
            }
        }
        None
    }

    /// Shows the window for `model` near the caret (C-71, C-72). `host_rect` is the caret as the host reports
    /// it. `last_good` remembers the last rect that was used, and is updated. Returns where the caret came
    /// from, so the caller can report E-27 when it was not the host. None means the window could not be
    /// created or drawn (E-25): the window is then hidden and inline composition continues.
    pub fn show(
        &mut self,
        owner: HWND,
        model: Model,
        style: Style,
        host_rect: Option<RectPx>,
        last_good: &mut Option<RectPx>,
    ) -> Option<CaretSource> {
        // F-03: if the owner window closed and destroyed our owned popup, or the owner changed, discard the
        // dead/stale HWND and recreate cleanly.
        if let Some(h) = self.hwnd
            && (!self.is_live(h) || self.owner != Some(owner))
        {
            self.destroy_current();
        }
        let was_visible = self.visible;
        if self.hwnd.is_none() {
            self.hwnd = Some(self.create(owner)?);
        }
        let hwnd = self.hwnd?;
        let owner_client = client_rect_on_screen(owner);
        let monitors = monitor_rects();
        let (caret, source) = resolve_caret(host_rect, &monitors, *last_good, owner_client);
        if source == CaretSource::Host {
            *last_good = Some(caret);
        }
        let dpi = dpi_for(hwnd, caret);
        let widths = self.render_op(|r| r.measure(&model, &style, dpi));
        let Some(widths) = widths else {
            self.hide();
            return None;
        };
        let painted = plan(model, style, dpi, widths);
        let size = SizePx {
            w: painted.width,
            h: painted.height,
        };
        let work = work_area_of(caret);
        let gap = px(GAP_DIP as f32, dpi);
        let (x, y) = place_candidate_window(caret, size, work, gap);
        if self
            .render_op(|r| r.render(hwnd, (x, y), &painted))
            .is_none()
        {
            self.hide();
            return None;
        }
        let prev_highlight = self
            .shared
            .painted
            .borrow()
            .as_ref()
            .map(|p| p.model.highlighted);
        let highlight = painted.model.highlighted;
        let snap = build_uia_snapshot(x, y, &painted);
        *self
            .shared
            .uia_snapshot
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(snap);
        *self.shared.painted.borrow_mut() = Some(painted);
        // SAFETY: the window is live; SWP_NOACTIVATE keeps focus where it is (C-70). The layered contents and
        // position were set by `render`; this makes the window visible on top without activating it.
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                x,
                y,
                size.w,
                size.h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            NotifyWinEvent(
                if self.visible {
                    EVENT_IME_CHANGE
                } else {
                    EVENT_IME_SHOW
                },
                hwnd,
                OBJID_CLIENT,
                0,
            );
        }
        self.visible = true;
        // C-76: the list opens, and its highlight moved.
        let uia_snap = self.shared.uia_snapshot.clone();
        if !was_visible {
            crate::uia::raise_list_event(hwnd, uia_snap.clone(), UIA_MenuOpenedEventId);
        }
        if !was_visible || prev_highlight != Some(highlight) {
            crate::uia::raise_item_selected(hwnd, uia_snap, highlight);
        }
        Some(source)
    }

    /// Hides the window (C-62, C-71). Raises the hide event when it was visible (C-77).
    pub fn hide(&mut self) {
        *self
            .shared
            .uia_snapshot
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;
        if let Some(hwnd) = self.hwnd {
            if !self.is_live(hwnd) {
                self.hwnd = None;
                self.owner = None;
                self.visible = false;
                return;
            }
            if self.visible {
                // SAFETY: `self.is_live(hwnd)` confirmed the window is still alive.
                unsafe {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                    NotifyWinEvent(EVENT_IME_HIDE, hwnd, OBJID_CLIENT, 0);
                }
                // C-76: the list closes.
                crate::uia::raise_list_event(
                    hwnd,
                    self.shared.uia_snapshot.clone(),
                    UIA_MenuClosedEventId,
                );
            }
        }
        self.visible = false;
    }
}

impl Default for CandidateWindow {
    fn default() -> Self {
        Self::new()
    }
}

/// The owner's client rectangle in screen coordinates, or a 1x1 rect at the origin when there is no owner.
fn client_rect_on_screen(owner: HWND) -> RectPx {
    if owner.0.is_null() {
        return RectPx {
            left: 0,
            top: 0,
            right: 1,
            bottom: 1,
        };
    }
    let mut r = RECT::default();
    let mut origin = POINT::default();
    // SAFETY: the owner handle comes from the host; if it is stale the calls fail and the defaults stay.
    unsafe {
        let _ = GetClientRect(owner, &mut r);
        let _ = windows::Win32::Graphics::Gdi::ClientToScreen(owner, &mut origin);
    }
    RectPx {
        left: origin.x,
        top: origin.y,
        right: origin.x + r.right,
        bottom: origin.y + r.bottom,
    }
}

impl Drop for CandidateWindow {
    fn drop(&mut self) {
        self.destroy_current();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Item;
    use rpy_core::{Theme, style};
    use rpy_engine::Script;
    use windows::Win32::UI::WindowsAndMessaging::GetClassInfoExW;

    fn sample_model(has_next: bool) -> Model {
        Model {
            items: vec![
                Item {
                    label: "1".to_string(),
                    text: "你".to_string(),
                },
                Item {
                    label: "2".to_string(),
                    text: "尼".to_string(),
                },
            ],
            highlighted: 0,
            has_prev: false,
            has_next,
        }
    }

    #[test]
    fn dip_scales_with_dpi() {
        assert_eq!(px(8.0, 96), 8);
        assert_eq!(px(8.0, 144), 12);
    }

    #[test]
    fn signed_coordinates_unpack_negative_values() {
        // Low word -1 and high word -2 (as a packed LPARAM).
        let packed = (((-2i32) as u32 & 0xFFFF) << 16 | ((-1i32) as u32 & 0xFFFF)) as isize;
        assert_eq!(signed_low(packed), -1);
        assert_eq!(signed_high(packed), -2);
    }

    #[test]
    fn plan_lays_out_one_row_with_a_next_arrow() {
        let st = style(Theme::Light, Script::Simplified, None, 0);
        let (pad_v, spacing) = (px(st.padding_v_dip, 96), px(st.candidate_spacing_dip, 96));
        let p = plan(sample_model(true), st, 96, vec![(10, 20), (10, 20)]);
        assert_eq!(p.spans.len(), 2);
        // The next arrow follows the last candidate after one candidate spacing (C-74).
        assert_eq!(p.arrows, vec![(p.spans[1].right + spacing, true)]);
        // Two candidates, then the next arrow.
        assert_eq!(p.hits.len(), 3);
        assert_eq!(p.hits.last().map(|h| h.1), Some(Click::Next));
        assert_eq!(p.height, p.line_h + 2 * pad_v);
        assert!(p.width > p.spans[1].right);
    }

    #[test]
    fn plan_scales_the_height_with_the_dpi() {
        let at_96 = plan(
            sample_model(false),
            style(Theme::Light, Script::Simplified, None, 0),
            96,
            vec![(10, 20), (10, 20)],
        );
        let at_144 = plan(
            sample_model(false),
            style(Theme::Light, Script::Simplified, None, 0),
            144,
            vec![(10, 20), (10, 20)],
        );
        assert!(at_144.height > at_96.height);
        assert!(at_144.line_h > at_96.line_h);
    }

    #[test]
    fn plan_keeps_the_widths_it_was_given() {
        let p = plan(
            sample_model(false),
            style(Theme::Dark, Script::Traditional, None, 0),
            96,
            vec![(7, 30), (9, 11)],
        );
        assert_eq!(p.widths, vec![(7, 30), (9, 11)]);
        assert!(p.arrows.is_empty());
    }

    #[test]
    fn the_class_name_is_nul_terminated_utf16() {
        // fix_note.md §11: without the NUL the system reads past the buffer for the class name.
        let w = wide(WINDOW_CLASS);
        assert_eq!(w.last(), Some(&0));
        assert_eq!(w.len(), WINDOW_CLASS.len() + 1);
        assert_eq!(String::from_utf16_lossy(&w[..w.len() - 1]), WINDOW_CLASS);
        assert_eq!(
            WINDOW_CLASS, "RustPinyin.CandidateWindow",
            "the locked tests find the class by this name"
        );
    }

    #[test]
    fn the_compile_time_class_name_matches_the_runtime_encoding() {
        // DllMain reads CLASS_NAME without allocating, so the static must be the same string as `wide`.
        assert_eq!(CLASS_NAME.to_vec(), wide(WINDOW_CLASS));
        assert_eq!(CLASS_NAME[CLASS_NAME.len() - 1], 0);
    }

    /// True when the class is registered for `hinst` (an application-local class).
    fn class_registered_for(hinst: HINSTANCE) -> bool {
        let mut wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            ..Default::default()
        };
        // SAFETY: `wc` is a valid out structure; the class name is the static NUL-terminated name.
        unsafe { GetClassInfoExW(Some(hinst), PCWSTR(CLASS_NAME.as_ptr()), &mut wc) }.is_ok()
    }

    #[test]
    fn the_window_class_is_registered_once_per_load_and_is_removed_on_unload() {
        // fix_note.md §4 items 1 and 2: registration is repeatable, and unloading the image removes the class.
        let _serial = CLASS_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let hinst: HINSTANCE = crate::register::module_handle().into();
        assert!(register_class(), "the class registers");
        assert!(
            register_class(),
            "a second call finds the class registered by this load"
        );
        assert!(class_registered_for(hinst));
        unregister_class(hinst);
        assert!(
            !class_registered_for(hinst),
            "unregistering removes the class"
        );
        assert!(
            register_class(),
            "registration works again after the class was removed"
        );
        unregister_class(hinst);
        assert!(!class_registered_for(hinst));
    }

    #[test]
    fn contain_returns_the_value_when_nothing_panics() {
        assert_eq!(contain(|| 5, || 7), 5);
    }

    #[test]
    fn contain_gives_the_fallback_when_the_body_panics() {
        // C-68: a panic never unwinds out of the window procedure; the default result is returned instead.
        assert_eq!(contain(|| -> i32 { panic!("boom") }, || 7), 7);
    }

    #[test]
    fn a_panicking_click_handler_does_not_unwind_through_the_window_procedure() {
        // The wheel and the click paths reach the handler through `fire`, inside `contain`, as `wnd_proc` does.
        let shared = Shared {
            painted: RefCell::new(None),
            on_click: RefCell::new(Some(Rc::new(|_| panic!("handler fails")))),
            uia_root: RefCell::new(None),
            uia_snapshot: Arc::new(Mutex::new(None)),
            destroyed: Cell::new(false),
        };
        let result = contain(
            || {
                fire(&shared, Click::Next);
                1
            },
            || 0,
        );
        assert_eq!(
            result, 0,
            "the panic is contained and the fallback returned"
        );
    }
}
