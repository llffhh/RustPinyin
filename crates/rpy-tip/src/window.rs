//! The candidate window (C-70 to C-75, C-77, C-78): one layered, non-activating, top-most popup row drawn with
//! GDI. It is created only while candidates exist (C-71). It never takes focus or activation.

use std::cell::RefCell;
use std::sync::Once;
use std::sync::atomic::{AtomicBool, Ordering};

use rpy_core::{CaretSource, RectPx, Rgba, SizePx, Style, place_candidate_window, resolve_caret};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreatePen, CreateSolidBrush, DeleteObject, EndPaint,
    EnumDisplayMonitors, FONT_CHARSET, FONT_CLIP_PRECISION, FONT_OUTPUT_PRECISION, FONT_QUALITY,
    FillRect, GetDC, GetMonitorInfoW, GetTextExtentPoint32W, HDC, HMONITOR, InvalidateRect,
    MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect, PAINTSTRUCT, PS_SOLID, ReleaseDC,
    RoundRect, SelectObject, SetBkMode, SetTextColor, TRANSPARENT, TextOutW,
};
use windows::Win32::UI::Accessibility::{
    NotifyWinEvent, UIA_MenuClosedEventId, UIA_MenuOpenedEventId,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CS_DROPSHADOW, CreateWindowExW, DefWindowProcW, DestroyWindow,
    EVENT_OBJECT_IME_CHANGE, EVENT_OBJECT_IME_HIDE, EVENT_OBJECT_IME_SHOW, GWLP_USERDATA,
    GetClientRect, GetWindowLongPtrW, GetWindowRect, HWND_TOPMOST, IsWindowVisible, LWA_ALPHA,
    LWA_COLORKEY, RegisterClassExW, SW_HIDE, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow, WM_GETOBJECT,
    WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEWHEEL, WM_NCCREATE, WM_NCDESTROY, WM_PAINT,
    WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{BOOL, HSTRING, PCWSTR};

use crate::layout::{Model, RowMetrics, Span, layout_row};

/// What a click or wheel tick asks for (C-75).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Click {
    Candidate(usize),
    Prev,
    Next,
}

/// The colour key that the corners are painted with, so they show through the layered window.
const COLOR_KEY: COLORREF = COLORREF(0x00FF_00FF);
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
const WINDOW_CLASS: &str = "RustPinyin.CandidateWindow";

/// The window's state, shared with the window procedure. It lives in a box owned by `CandidateWindow`, so
/// its address is stable while the window exists.
struct Shared {
    painted: RefCell<Option<Painted>>,
    on_click: RefCell<Option<ClickHandler>>,
}

/// The mouse-click callback installed by the text service.
type ClickHandler = Box<dyn Fn(Click)>;

/// Everything the paint and hit-test code needs, computed when the window is shown.
#[derive(Clone)]
struct Painted {
    model: Model,
    style: Style,
    dpi: u32,
    width: i32,
    height: i32,
    spans: Vec<Span>,
    hits: Vec<(RECT, Click)>,
    arrows: Vec<(i32, bool)>,
}

/// The candidate window owned by a text service instance.
pub struct CandidateWindow {
    hwnd: Option<HWND>,
    shared: Box<Shared>,
    visible: bool,
}

/// Dip to pixel conversion for the monitor DPI.
fn px(dip: f32, dpi: u32) -> i32 {
    (dip * dpi as f32 / 96.0).round() as i32
}

/// The line height for a style's point size at a DPI (about 1.5 times the em size).
fn text_height(style: &Style, dpi: u32) -> i32 {
    (style.font_size_pt * dpi as f32 / 72.0 * 1.5).round() as i32
}

fn colorref(c: Rgba) -> COLORREF {
    COLORREF(u32::from(c.r) | (u32::from(c.g) << 8) | (u32::from(c.b) << 16))
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

/// The font for a style at a DPI. The face falls back through GDI's font mapping when it is missing.
unsafe fn make_font(style: &Style, dpi: u32) -> windows::Win32::Graphics::Gdi::HFONT {
    let height = -((style.font_size_pt * dpi as f32 / 72.0).round() as i32);
    let face = HSTRING::from(style.font_family);
    // SAFETY: the face name is a valid wide string for the call.
    unsafe {
        CreateFontW(
            height,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            FONT_CHARSET(1),
            FONT_OUTPUT_PRECISION(0),
            FONT_CLIP_PRECISION(0),
            FONT_QUALITY(5),
            0,
            PCWSTR(face.as_ptr()),
        )
    }
}

/// Measures every candidate's label and text width in device pixels.
fn measure(model: &Model, style: &Style, dpi: u32) -> Vec<(i32, i32)> {
    // SAFETY: the screen DC is released before returning; the font is deleted after use.
    unsafe {
        let hdc = GetDC(None);
        let font = make_font(style, dpi);
        let old = SelectObject(hdc, font.into());
        let widths = model
            .items
            .iter()
            .map(|it| (text_width(hdc, &it.label), text_width(hdc, &it.text)))
            .collect();
        SelectObject(hdc, old);
        let _ = DeleteObject(font.into());
        ReleaseDC(None, hdc);
        widths
    }
}

fn text_width(hdc: HDC, s: &str) -> i32 {
    let w = wide(s);
    let mut size = windows::Win32::Foundation::SIZE::default();
    // SAFETY: `w` is a valid buffer of `w.len()` code units for the call.
    let _ = unsafe { GetTextExtentPoint32W(hdc, &w, &mut size) };
    size.cx
}

/// Computes the full paint plan for a model: sizes, spans, hit rectangles and arrow positions.
fn plan(model: Model, style: Style, dpi: u32) -> Painted {
    let widths = measure(&model, &style, dpi);
    let m = RowMetrics {
        pad_h: px(style.padding_h_dip, dpi),
        spacing: px(style.candidate_spacing_dip, dpi),
        label_gap: px(style.label_gap_dip, dpi),
        arrow_w: px(ARROW_W_DIP, dpi),
    };
    let (spans, width) = layout_row(&widths, m, model.has_prev, model.has_next);
    let height = text_height(&style, dpi) + 2 * px(style.padding_v_dip, dpi);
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
    // SAFETY: `lp` is the address of a Vec<RECT> that `monitor_rects` keeps alive for the enumeration.
    unsafe {
        let out = &mut *(lp.0 as *mut Vec<RECT>);
        out.push(*rect);
    }
    BOOL(1)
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

unsafe fn paint(hwnd: HWND, shared: &Shared) {
    let mut ps = PAINTSTRUCT::default();
    // SAFETY: `hwnd` is the window being painted; EndPaint pairs with BeginPaint below.
    let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
    if let Some(p) = shared.painted.borrow().as_ref() {
        draw(hdc, p);
    }
    // SAFETY: pairs with the BeginPaint above.
    unsafe {
        let _ = EndPaint(hwnd, &ps);
    }
}

fn draw(hdc: HDC, p: &Painted) {
    let s = &p.style;
    let dpi = p.dpi;
    let client = RECT {
        left: 0,
        top: 0,
        right: p.width,
        bottom: p.height,
    };
    // SAFETY: every GDI object created here is selected out and deleted before returning; the DC belongs to
    // the paint cycle the caller opened.
    unsafe {
        let key = CreateSolidBrush(COLOR_KEY);
        FillRect(hdc, &client, key);
        let _ = DeleteObject(key.into());

        let bg = CreateSolidBrush(colorref(s.background));
        let border = CreatePen(
            PS_SOLID,
            px(s.border_width_dip, dpi).max(1),
            colorref(s.border),
        );
        let old_brush = SelectObject(hdc, bg.into());
        let old_pen = SelectObject(hdc, border.into());
        let radius = px(s.corner_radius_dip, dpi) * 2;
        let _ = RoundRect(hdc, 0, 0, p.width, p.height, radius, radius);
        SelectObject(hdc, old_brush);
        SelectObject(hdc, old_pen);
        let _ = DeleteObject(bg.into());
        let _ = DeleteObject(border.into());

        let font = make_font(s, dpi);
        let old_font = SelectObject(hdc, font.into());
        SetBkMode(hdc, TRANSPARENT);
        let line_h = text_height(s, dpi);
        let text_top = (p.height - line_h) / 2;
        let highlight = CreateSolidBrush(colorref(s.highlight_background));
        let pad = px(HIGHLIGHT_PAD_DIP, dpi);
        let radius_h = px(s.highlight_radius_dip, dpi) * 2;

        for (i, (item, span)) in p.model.items.iter().zip(&p.spans).enumerate() {
            let selected = i == p.model.highlighted;
            if selected {
                let old = SelectObject(hdc, highlight.into());
                let _ = RoundRect(
                    hdc,
                    span.left - pad,
                    text_top - pad,
                    span.right + pad,
                    text_top + line_h + pad,
                    radius_h,
                    radius_h,
                );
                SelectObject(hdc, old);
            }
            let label_w = text_width(hdc, &item.label);
            let label_color = if selected { s.highlight_text } else { s.index };
            let text_color = if selected { s.highlight_text } else { s.text };
            SetTextColor(hdc, colorref(label_color));
            draw_text(hdc, span.left, text_top, &item.label);
            SetTextColor(hdc, colorref(text_color));
            draw_text(
                hdc,
                span.left + label_w + px(s.label_gap_dip, dpi),
                text_top,
                &item.text,
            );
        }
        let _ = DeleteObject(highlight.into());

        SetTextColor(hdc, colorref(s.arrow));
        for (x, next) in &p.arrows {
            draw_text(
                hdc,
                *x,
                text_top,
                if *next { "\u{203A}" } else { "\u{2039}" },
            );
        }
        SelectObject(hdc, old_font);
        let _ = DeleteObject(font.into());
    }
}

fn draw_text(hdc: HDC, x: i32, y: i32, s: &str) {
    let w = wide(s);
    // SAFETY: `w` is a valid buffer for the call.
    unsafe {
        let _ = TextOutW(hdc, x, y, &w);
    }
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

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCCREATE => {
            // SAFETY: for WM_NCCREATE, lParam points to the CREATESTRUCTW that CreateWindowExW built, and its
            // lpCreateParams is the Shared box address passed by `CandidateWindow::create`.
            unsafe {
                let cs = &*(lp.0 as *const CREATESTRUCTW);
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
            }
            LRESULT(1)
        }
        WM_NCDESTROY => {
            // SAFETY: clears the pointer before the box can be dropped.
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            }
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE),
        WM_PAINT => {
            // SAFETY: the user data pointer is the live Shared box while the window exists.
            if let Some(shared) = unsafe { shared_of(hwnd) } {
                // SAFETY: called from WM_PAINT for this window.
                unsafe { paint(hwnd, shared) };
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (x, y) = (signed_low(lp.0), signed_high(lp.0));
            // SAFETY: see WM_PAINT.
            if let Some(shared) = unsafe { shared_of(hwnd) } {
                dispatch_click(shared, x, y);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = signed_high(wp.0 as isize);
            // SAFETY: see WM_PAINT.
            if let Some(shared) = unsafe { shared_of(hwnd) } {
                let click = if delta > 0 { Click::Prev } else { Click::Next };
                fire(shared, click);
            }
            LRESULT(0)
        }
        WM_GETOBJECT => match crate::uia::answer_get_object(hwnd, wp, lp) {
            Some(r) => r,
            // SAFETY: forwards the unchanged arguments to the default procedure.
            None => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
        },
        // SAFETY: forwards the unchanged arguments to the default procedure.
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

/// The Shared box behind the window, or None before WM_NCCREATE or after WM_NCDESTROY.
///
/// # Safety
/// `hwnd` must be a window created by `CandidateWindow`.
unsafe fn shared_of<'a>(hwnd: HWND) -> Option<&'a Shared> {
    // SAFETY: the user data is either 0 or the address of a live Shared box.
    let p = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const Shared;
    // SAFETY: a non-null pointer here is the live box, kept alive by its owner.
    unsafe { p.as_ref() }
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
pub struct UiaSnapshot {
    /// The displayed text and the screen rectangle of each candidate on the page.
    pub items: Vec<(String, RectPx)>,
    /// The highlighted index on the page.
    pub highlight: usize,
    /// The window's screen rectangle.
    pub bounds: RectPx,
}

/// The UI Automation snapshot of a candidate window (C-76).
pub fn uia_snapshot(hwnd: HWND) -> Option<UiaSnapshot> {
    // SAFETY: the window handle comes from a provider; the shared box is read only while the window exists.
    let shared = unsafe { shared_of(hwnd) }?;
    let painted = shared.painted.try_borrow().ok()?;
    let p = painted.as_ref()?;
    let mut origin = POINT::default();
    let mut bounds = RECT::default();
    // SAFETY: plain queries on the window handle; both out pointers are locals.
    let visible = unsafe {
        let _ = windows::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut origin);
        let _ = GetWindowRect(hwnd, &mut bounds);
        IsWindowVisible(hwnd).as_bool()
    };
    let items = if visible {
        p.model
            .items
            .iter()
            .zip(&p.spans)
            .map(|(it, span)| {
                (
                    it.text.clone(),
                    RectPx {
                        left: origin.x + span.left,
                        top: origin.y,
                        right: origin.x + span.right,
                        bottom: origin.y + p.height,
                    },
                )
            })
            .collect()
    } else {
        Vec::new()
    };
    Some(UiaSnapshot {
        items,
        highlight: p.model.highlighted,
        bounds: to_rectpx(bounds),
    })
}

/// C-75 and C-76: selects candidate `index` on the page, as a click does. False when the window is gone.
pub fn select_candidate(hwnd: HWND, index: usize) -> bool {
    // SAFETY: see `uia_snapshot`.
    let Some(shared) = (unsafe { shared_of(hwnd) }) else {
        return false;
    };
    fire(shared, Click::Candidate(index));
    true
}

fn fire(shared: &Shared, click: Click) {
    let handler = match shared.on_click.try_borrow() {
        Ok(h) => h,
        Err(_) => return,
    };
    if let Some(f) = handler.as_ref() {
        f(click);
    }
}

static REGISTER: Once = Once::new();
static CLASS_OK: AtomicBool = AtomicBool::new(false);

/// Registers the window class once for this process.
fn register_class() -> bool {
    REGISTER.call_once(|| {
        let class: &'static [u16] = Box::leak(wide(WINDOW_CLASS).into_boxed_slice());
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_DROPSHADOW,
            lpfnWndProc: Some(wnd_proc),
            hInstance: crate::register::module_handle().into(),
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        // SAFETY: the class name and procedure live for the program; the module handle is this DLL's.
        let atom = unsafe { RegisterClassExW(&wc) };
        CLASS_OK.store(atom != 0, Ordering::SeqCst);
    });
    CLASS_OK.load(Ordering::SeqCst)
}

impl CandidateWindow {
    pub fn new() -> CandidateWindow {
        CandidateWindow {
            hwnd: None,
            shared: Box::new(Shared {
                painted: RefCell::new(None),
                on_click: RefCell::new(None),
            }),
            visible: false,
        }
    }

    /// Sets the handler that receives clicks and wheel ticks (C-75).
    pub fn set_click_handler(&mut self, f: Box<dyn Fn(Click)>) {
        *self.shared.on_click.borrow_mut() = Some(f);
    }

    fn create(&mut self, owner: HWND) -> Option<HWND> {
        if !register_class() {
            return None;
        }
        let class = wide(WINDOW_CLASS);
        // C-73: the window is created under the per-monitor-v2 context of this thread; the previous context
        // is restored straight away, so the process awareness is never changed (INV-15).
        // SAFETY: the context switch is paired with the restore below.
        let prev =
            unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        // SAFETY: the class is registered; the Shared box outlives the window (CandidateWindow owns both and
        // destroys the window first in Drop).
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
                PCWSTR(class.as_ptr()),
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                if owner.0.is_null() { None } else { Some(owner) },
                None,
                Some(crate::register::module_handle().into()),
                Some(&*self.shared as *const Shared as *const std::ffi::c_void),
            )
        };
        // SAFETY: restores the context captured above.
        unsafe {
            SetThreadDpiAwarenessContext(prev);
        }
        let hwnd = hwnd.ok()?;
        // SAFETY: a valid layered window; colour key for the corners and full opacity elsewhere.
        unsafe {
            let _ = SetLayeredWindowAttributes(hwnd, COLOR_KEY, 255, LWA_COLORKEY | LWA_ALPHA);
        }
        Some(hwnd)
    }

    /// Shows the window for `model` near the caret (C-71, C-72). `host_rect` is the caret as the host reports
    /// it. `last_good` remembers the last rect that was used, and is updated. Returns where the caret came
    /// from, so the caller can report E-27 when it was not the host.
    pub fn show(
        &mut self,
        owner: HWND,
        model: Model,
        style: Style,
        host_rect: Option<RectPx>,
        last_good: &mut Option<RectPx>,
    ) -> Option<CaretSource> {
        let was_visible = self.visible;
        if self.hwnd.is_none() {
            self.hwnd = Some(self.create(owner)?);
        }
        let hwnd = self.hwnd?;
        // SAFETY: the window handle is live while `self.hwnd` is Some.
        let dpi = unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd) };
        let dpi = if dpi == 0 { 96 } else { dpi };
        let painted = plan(model, style, dpi);
        let size = SizePx {
            w: painted.width,
            h: painted.height,
        };
        let owner_client = client_rect_on_screen(owner);
        let monitors = monitor_rects();
        let (caret, source) = resolve_caret(host_rect, &monitors, *last_good, owner_client);
        if source == CaretSource::Host {
            *last_good = Some(caret);
        }
        let work = work_area_of(caret);
        let gap = px(GAP_DIP as f32, dpi);
        let (x, y) = place_candidate_window(caret, size, work, gap);
        let prev_highlight = self
            .shared
            .painted
            .borrow()
            .as_ref()
            .map(|p| p.model.highlighted);
        let highlight = painted.model.highlighted;
        *self.shared.painted.borrow_mut() = Some(painted);
        // SAFETY: the window is live; SWP_NOACTIVATE keeps focus where it is (C-70).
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
            let _ = InvalidateRect(Some(hwnd), None, true);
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
        if !was_visible {
            crate::uia::raise_list_event(hwnd, UIA_MenuOpenedEventId);
        }
        if !was_visible || prev_highlight != Some(highlight) {
            crate::uia::raise_item_selected(hwnd, highlight);
        }
        Some(source)
    }

    /// Hides the window (C-62, C-71). Raises the hide event when it was visible (C-77).
    pub fn hide(&mut self) {
        if let Some(hwnd) = self.hwnd
            && self.visible
        {
            // SAFETY: the window is live while `self.hwnd` is Some.
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
                NotifyWinEvent(EVENT_IME_HIDE, hwnd, OBJID_CLIENT, 0);
            }
            // C-76: the list closes.
            crate::uia::raise_list_event(hwnd, UIA_MenuClosedEventId);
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
        if let Some(hwnd) = self.hwnd.take() {
            // SAFETY: destroys the window this object created; WM_NCDESTROY clears its user data pointer.
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dip_scales_with_dpi() {
        assert_eq!(px(8.0, 96), 8);
        assert_eq!(px(8.0, 144), 12);
    }

    #[test]
    fn colour_packs_as_bgr() {
        let c = colorref(Rgba {
            r: 0x11,
            g: 0x22,
            b: 0x33,
            a: 255,
        });
        assert_eq!(c.0, 0x0033_2211);
    }

    #[test]
    fn signed_coordinates_unpack_negative_values() {
        // Low word -1 and high word -2 (as a packed LPARAM).
        let packed = (((-2i32) as u32 & 0xFFFF) << 16 | ((-1i32) as u32 & 0xFFFF)) as isize;
        assert_eq!(signed_low(packed), -1);
        assert_eq!(signed_high(packed), -2);
    }
}
