//! The candidate window's drawing (C-41, C-74, INV-19), with Direct2D and DirectWrite (design B.1).
//!
//! One row is drawn with a Direct2D DC render target into a 32-bit premultiplied DIB. `UpdateLayeredWindow`
//! presents the DIB with per-pixel alpha, so the rounded corners and the shadow show through the layered window.
//! The render target is 96 DPI, so every coordinate here is already in physical pixels: DIP values are converted
//! with the monitor DPI before they reach this module (C-73).
//!
//! Failures are values, never panics. The window recreates the renderer when a call fails (C-78).

use std::ffi::c_void;
use std::ptr::null_mut;

use rpy_core::{Rgba, Style};
use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::{COLORREF, E_FAIL, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE,
    D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateFactory, ID2D1DCRenderTarget,
    ID2D1Factory, ID2D1SolidColorBrush, ID2D1StrokeStyle,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_METRICS, DWriteCreateFactory, IDWriteFactory,
    IDWriteFontCollection, IDWriteTextFormat, IDWriteTextLayout,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, HBITMAP, HDC,
    HGDIOBJ, RGBQUAD, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow};
use windows::core::{HSTRING, PCWSTR, Result};

use crate::layout::Model;
use crate::window::Painted;

/// The render target's DPI. One DIP is one pixel on it, so DIP sizes are pre-scaled to pixels.
const TARGET_DPI: f32 = 96.0;
/// The largest width or height a text layout may take. Measuring uses it as "unbounded".
const LAYOUT_LIMIT: f32 = 10_000.0;
/// The offset of the subtle shadow, in DIPs (C-41, `shadow = true`).
const SHADOW_DIP: f32 = 1.0;
/// The alpha of the shadow, as a byte (black at about 19 percent).
const SHADOW_ALPHA: u8 = 0x30;
/// The previous and next paging arrows (C-74).
const ARROW_PREV: &str = "\u{2039}";
const ARROW_NEXT: &str = "\u{203A}";

/// A DIP value in physical pixels, without rounding, for radii and strokes.
fn dip_px(dip: f32, dpi: u32) -> f32 {
    dip * dpi as f32 / TARGET_DPI
}

/// A colour as Direct2D's float colour (non-premultiplied; the target premultiplies on output).
fn colour(c: Rgba) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: f32::from(c.r) / 255.0,
        g: f32::from(c.g) / 255.0,
        b: f32::from(c.b) / 255.0,
        a: f32::from(c.a) / 255.0,
    }
}

/// A rounded rectangle in pixels with one radius for both axes.
fn rounded(left: f32, top: f32, right: f32, bottom: f32, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left,
            top,
            right,
            bottom,
        },
        radiusX: radius,
        radiusY: radius,
    }
}

/// The two text formats of a paint: candidate text and the smaller label text (C-41).
struct Formats {
    text: IDWriteTextFormat,
    label: IDWriteTextFormat,
}

/// The factories and the drawing surface for one candidate window. Created lazily by the window and dropped when a
/// call fails, so the next attempt recreates it (C-78).
pub struct Renderer {
    d2d: ID2D1Factory,
    dwrite: IDWriteFactory,
    surface: Option<Surface>,
}

impl Renderer {
    /// Creates the Direct2D and DirectWrite factories. Both are single-apartment objects for this thread.
    pub fn new() -> Result<Renderer> {
        // SAFETY: plain factory creation with no options; the result is owned by the Renderer.
        let d2d: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }?;
        // SAFETY: plain factory creation; the result is owned by the Renderer.
        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }?;
        Ok(Renderer {
            d2d,
            dwrite,
            surface: None,
        })
    }

    /// The advance widths of each candidate's label and text, in pixels, in the order of the model (C-74).
    pub fn measure(&self, model: &Model, style: &Style, dpi: u32) -> Result<Vec<(i32, i32)>> {
        let formats = formats(&self.dwrite, style, dpi)?;
        model
            .items
            .iter()
            .map(|item| {
                let label = advance(&self.dwrite, &formats.label, &item.label)?;
                let text = advance(&self.dwrite, &formats.text, &item.text)?;
                Ok((label, text))
            })
            .collect()
    }

    /// Draws `p` into the surface without presenting it (the window presents it with `render`).
    pub fn paint(&mut self, p: &Painted) -> Result<()> {
        self.ensure_surface(p.width, p.height)?;
        let surface = self
            .surface
            .as_ref()
            .ok_or_else(|| windows::core::Error::from_hresult(E_FAIL))?;
        draw(&self.dwrite, &surface.target, p)
    }

    /// Draws `p` and presents it with its top-left corner at `origin`, as the layered window's contents (C-70).
    pub fn render(&mut self, hwnd: HWND, origin: (i32, i32), p: &Painted) -> Result<()> {
        self.paint(p)?;
        let surface = self
            .surface
            .as_ref()
            .ok_or_else(|| windows::core::Error::from_hresult(E_FAIL))?;
        present(hwnd, surface.dc(), origin, p.width, p.height)
    }

    /// The alpha-premultiplied BGRA value of one pixel of the last painted surface (tests read the drawing back).
    #[cfg(test)]
    pub fn pixel(&self, x: i32, y: i32) -> Option<u32> {
        self.surface.as_ref()?.pixel(x, y)
    }

    fn ensure_surface(&mut self, width: i32, height: i32) -> Result<()> {
        let fits = self
            .surface
            .as_ref()
            .is_some_and(|s| s.width == width && s.height == height);
        if !fits {
            self.surface = None;
            self.surface = Some(Surface::new(&self.d2d, width, height)?);
        }
        Ok(())
    }
}

/// The text formats for a style at a DPI (C-41): the size is in points, and at 96 DPI one DIP is one pixel, so
/// points scale by dpi / 72. Labels use `label_size_ratio` of that size.
fn formats(dwrite: &IDWriteFactory, style: &Style, dpi: u32) -> Result<Formats> {
    let em = style.font_size_pt * dpi as f32 / 72.0;
    let family = HSTRING::from(style.font_family);
    // The locale picks the glyph variant for fallback characters: Traditional uses the JhengHei face (C-41).
    let locale = HSTRING::from(if style.font_family.contains("JhengHei") {
        "zh-TW"
    } else {
        "zh-CN"
    });
    Ok(Formats {
        text: create_format(dwrite, &family, &locale, em)?,
        label: create_format(dwrite, &family, &locale, em * style.label_size_ratio)?,
    })
}

/// One text format. No custom font collection is given, so the system fonts and DirectWrite's system font
/// fallback apply when the face is missing (C-74).
fn create_format(
    dwrite: &IDWriteFactory,
    family: &HSTRING,
    locale: &HSTRING,
    size: f32,
) -> Result<IDWriteTextFormat> {
    // SAFETY: the family and locale names are strings owned by the caller for the call.
    unsafe {
        dwrite.CreateTextFormat(
            PCWSTR(family.as_ptr()),
            Option::<&IDWriteFontCollection>::None,
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            PCWSTR(locale.as_ptr()),
        )
    }
}

/// The advance width of a line of text in pixels, rounded up.
fn advance(dwrite: &IDWriteFactory, format: &IDWriteTextFormat, text: &str) -> Result<i32> {
    let units: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: the buffer and the format live for the call.
    let layout = unsafe { dwrite.CreateTextLayout(&units, format, LAYOUT_LIMIT, LAYOUT_LIMIT) }?;
    let m = metrics(&layout)?;
    Ok(m.width.ceil() as i32)
}

fn metrics(layout: &IDWriteTextLayout) -> Result<DWRITE_TEXT_METRICS> {
    let mut m = DWRITE_TEXT_METRICS::default();
    // SAFETY: the out pointer is a local of the right type.
    unsafe { layout.GetMetrics(&mut m) }?;
    Ok(m)
}

/// The scratch DC, the DIB selected into it and the bits of that DIB. Dropping it restores the DC's original
/// object, then deletes the DIB and the DC.
struct Scratch {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u32,
}

/// Maximum candidate-window DIB dimension in pixels (SEC-16).
const MAX_DIB_DIM: i32 = 8192;

impl Scratch {
    fn new(width: i32, height: i32) -> Result<Scratch> {
        if !(1..=MAX_DIB_DIM).contains(&width) || !(1..=MAX_DIB_DIM).contains(&height) {
            return Err(windows::core::Error::from(
                windows::Win32::Foundation::E_INVALIDARG,
            ));
        }
        // SAFETY: a memory DC compatible with the screen; released in Drop.
        let dc = unsafe { CreateCompatibleDC(None) };
        let mut scratch = Scratch {
            dc,
            bitmap: HBITMAP::default(),
            previous: HGDIOBJ::default(),
            bits: null_mut(),
        };
        if scratch.dc.is_invalid() {
            return Err(windows::core::Error::from_thread());
        }
        // A 32-bit top-down DIB, so row 0 is the top of the window.
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            bmiColors: [RGBQUAD::default()],
        };
        let mut bits: *mut c_void = null_mut();
        // SAFETY: `info` describes a 32-bit DIB; the section is owned by `scratch` and freed in its Drop.
        scratch.bitmap =
            unsafe { CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) }?;
        scratch.bits = bits.cast::<u32>();
        // SAFETY: selects the section into the DC that owns it; the previous object is restored in Drop.
        let prev = unsafe { SelectObject(scratch.dc, scratch.bitmap.into()) };
        // SEC-16: SelectObject returns NULL or HGDI_ERROR (-1) on failure.
        if prev.0.is_null() || prev.0 as isize == -1 {
            return Err(windows::core::Error::from(
                windows::Win32::Foundation::E_FAIL,
            ));
        }
        scratch.previous = prev;
        Ok(scratch)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // SAFETY: each handle is released at most once, and the DC's original object is restored first.
        unsafe {
            if !self.previous.is_invalid() {
                let _ = SelectObject(self.dc, self.previous);
            }
            if !self.bitmap.is_invalid() {
                let _ = DeleteObject(self.bitmap.into());
            }
            if !self.dc.is_invalid() {
                let _ = DeleteDC(self.dc);
            }
        }
    }
}

/// The Direct2D target bound to a scratch DC, for one window size. The target is declared first, so it is
/// released before the DC it is bound to.
struct Surface {
    width: i32,
    height: i32,
    target: ID2D1DCRenderTarget,
    scratch: Scratch,
}

impl Surface {
    fn new(factory: &ID2D1Factory, width: i32, height: i32) -> Result<Surface> {
        let scratch = Scratch::new(width, height)?;
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: TARGET_DPI,
            dpiY: TARGET_DPI,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
        };
        // SAFETY: the properties are a local value for the call.
        let target = unsafe { factory.CreateDCRenderTarget(&props) }?;
        let bounds = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        // SAFETY: the DC holds the DIB selected above, and `bounds` lives for the call.
        unsafe { target.BindDC(scratch.dc, &bounds) }?;
        // Grayscale antialiasing: ClearType needs an opaque background, and this surface is per-pixel alpha.
        // SAFETY: a state setter on the live target.
        unsafe { target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE) };
        Ok(Surface {
            width,
            height,
            target,
            scratch,
        })
    }

    fn dc(&self) -> HDC {
        self.scratch.dc
    }

    #[cfg(test)]
    fn pixel(&self, x: i32, y: i32) -> Option<u32> {
        if x < 0 || y < 0 || x >= self.width || y >= self.height || self.scratch.bits.is_null() {
            return None;
        }
        let index = y as usize * self.width as usize + x as usize;
        // SAFETY: the DIB holds width x height u32 values and the index is inside it; the section outlives this
        // borrow because the Scratch owns it.
        Some(unsafe { *self.scratch.bits.add(index) })
    }
}

/// A solid brush of one colour on the target.
fn brush(target: &ID2D1DCRenderTarget, c: Rgba) -> Result<ID2D1SolidColorBrush> {
    let color = colour(c);
    // SAFETY: the colour is a local for the call; no brush properties are given.
    unsafe { target.CreateSolidColorBrush(&color, None) }
}

/// Draws one paint inside BeginDraw and EndDraw. EndDraw runs even when a drawing call failed, so the target is
/// never left in the drawing state.
fn draw(dwrite: &IDWriteFactory, target: &ID2D1DCRenderTarget, p: &Painted) -> Result<()> {
    // SAFETY: BeginDraw and EndDraw pair up on this target within this function.
    unsafe { target.BeginDraw() };
    let body = paint_row(dwrite, target, p);
    // SAFETY: pairs with the BeginDraw above.
    let end = unsafe { target.EndDraw(None, None) };
    body?;
    end
}

/// The row itself: background, shadow, border, highlight, labels, candidate text and paging arrows (C-74, C-41).
fn paint_row(dwrite: &IDWriteFactory, target: &ID2D1DCRenderTarget, p: &Painted) -> Result<()> {
    let s = &p.style;
    let dpi = p.dpi;
    let width = p.width as f32;
    let height = p.height as f32;
    let corner = dip_px(s.corner_radius_dip, dpi);
    let highlight_radius = dip_px(s.highlight_radius_dip, dpi);
    let shadow = if s.shadow {
        dip_px(SHADOW_DIP, dpi)
    } else {
        0.0
    };
    // The same formats as the measurement, so the drawn text matches the laid-out spans.
    let formats = formats(dwrite, s, dpi)?;

    let background = brush(target, s.background)?;
    let border = brush(target, s.border)?;
    let highlight = brush(target, s.highlight_background)?;
    let highlight_text = brush(target, s.highlight_text)?;
    let text = brush(target, s.text)?;
    let index = brush(target, s.index)?;
    let arrow = brush(target, s.arrow)?;

    if shadow > 0.0 {
        let shade = brush(
            target,
            Rgba {
                r: 0,
                g: 0,
                b: 0,
                a: SHADOW_ALPHA,
            },
        )?;
        // SAFETY: inside BeginDraw/EndDraw on this target.
        unsafe {
            target.FillRoundedRectangle(&rounded(0.0, shadow, width, height, corner), &shade);
        }
    }
    // SAFETY: inside BeginDraw/EndDraw on this target.
    unsafe {
        target.FillRoundedRectangle(
            &rounded(0.0, 0.0, width, height - shadow, corner),
            &background,
        );
    }
    let stroke = dip_px(s.border_width_dip, dpi).max(1.0);
    let inset = stroke / 2.0;
    // SAFETY: inside BeginDraw/EndDraw on this target; no stroke style (solid, default joins).
    unsafe {
        target.DrawRoundedRectangle(
            &rounded(
                inset,
                inset,
                width - inset,
                height - shadow - inset,
                (corner - inset).max(0.0),
            ),
            &border,
            stroke,
            Option::<&ID2D1StrokeStyle>::None,
        );
    }

    let line_h = p.line_h as f32;
    let text_top = ((p.height - p.line_h) / 2) as f32;
    let pad = p.pad as f32;
    let label_gap = p.label_gap as f32;
    for (i, ((item, span), (label_w, _))) in p
        .model
        .items
        .iter()
        .zip(&p.spans)
        .zip(&p.widths)
        .enumerate()
    {
        let selected = i == p.model.highlighted;
        if selected {
            // SAFETY: inside BeginDraw/EndDraw on this target.
            unsafe {
                target.FillRoundedRectangle(
                    &rounded(
                        span.left as f32 - pad,
                        text_top - pad,
                        span.right as f32 + pad,
                        text_top + line_h + pad,
                        highlight_radius,
                    ),
                    &highlight,
                );
            }
        }
        let (label_colour, text_colour) = if selected {
            (&highlight_text, &highlight_text)
        } else {
            (&index, &text)
        };
        let label_at = LineBox {
            x: span.left as f32,
            top: text_top,
            line_h,
        };
        draw_line(
            dwrite,
            target,
            &formats.label,
            &item.label,
            label_at,
            label_colour,
        )?;
        let text_at = LineBox {
            x: span.left as f32 + *label_w as f32 + label_gap,
            top: text_top,
            line_h,
        };
        draw_line(
            dwrite,
            target,
            &formats.text,
            &item.text,
            text_at,
            text_colour,
        )?;
    }
    for (x, next) in &p.arrows {
        let glyph = if *next { ARROW_NEXT } else { ARROW_PREV };
        let at = LineBox {
            x: *x as f32,
            top: text_top,
            line_h,
        };
        draw_line(dwrite, target, &formats.text, glyph, at, &arrow)?;
    }
    Ok(())
}

/// Where one line of text goes: its left edge, the top of its line box, and the line height.
#[derive(Clone, Copy)]
struct LineBox {
    x: f32,
    top: f32,
    line_h: f32,
}

/// Draws one line of text with its layout box centred in the line height (C-74).
fn draw_line(
    dwrite: &IDWriteFactory,
    target: &ID2D1DCRenderTarget,
    format: &IDWriteTextFormat,
    text: &str,
    at: LineBox,
    fill: &ID2D1SolidColorBrush,
) -> Result<()> {
    let units: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: the buffer and the format live for the call.
    let layout = unsafe { dwrite.CreateTextLayout(&units, format, LAYOUT_LIMIT, LAYOUT_LIMIT) }?;
    let m = metrics(&layout)?;
    let origin = Vector2 {
        x: at.x,
        y: at.top + (at.line_h - m.height) / 2.0,
    };
    // SAFETY: called inside BeginDraw/EndDraw on this target.
    unsafe {
        target.DrawTextLayout(origin, &layout, fill, D2D1_DRAW_TEXT_OPTIONS_NONE);
    }
    Ok(())
}

/// Presents the DIB with per-pixel alpha at `origin` (C-70). The screen DC is the destination.
fn present(hwnd: HWND, dc: HDC, origin: (i32, i32), width: i32, height: i32) -> Result<()> {
    let dst = POINT {
        x: origin.0,
        y: origin.1,
    };
    let size = SIZE {
        cx: width,
        cy: height,
    };
    let src = POINT { x: 0, y: 0 };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    // SAFETY: the DC holds the painted DIB; the arguments are locals for the call; a null destination DC means the
    // screen.
    unsafe {
        UpdateLayeredWindow(
            hwnd,
            None,
            Some(&dst),
            Some(&size),
            Some(dc),
            Some(&src),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_become_unit_floats() {
        let c = colour(Rgba {
            r: 255,
            g: 0,
            b: 128,
            a: 255,
        });
        assert_eq!(c.r, 1.0);
        assert_eq!(c.g, 0.0);
        assert!((c.b - 128.0 / 255.0).abs() < 1e-6);
        assert_eq!(c.a, 1.0);
    }

    #[test]
    fn translucent_colours_keep_their_alpha() {
        let c = colour(Rgba {
            r: 0,
            g: 0,
            b: 0,
            a: SHADOW_ALPHA,
        });
        assert!((c.a - 48.0 / 255.0).abs() < 1e-6);
    }

    #[test]
    fn dip_converts_by_the_monitor_dpi() {
        assert_eq!(dip_px(8.0, 96), 8.0);
        assert_eq!(dip_px(8.0, 144), 12.0);
        assert_eq!(dip_px(4.0, 192), 8.0);
    }

    #[test]
    fn rounded_rectangles_carry_one_radius_on_both_axes() {
        let r = rounded(1.0, 2.0, 30.0, 40.0, 6.0);
        assert_eq!((r.rect.left, r.rect.top), (1.0, 2.0));
        assert_eq!((r.rect.right, r.rect.bottom), (30.0, 40.0));
        assert_eq!((r.radiusX, r.radiusY), (6.0, 6.0));
    }

    /// Paints one candidate row with Direct2D and reads the premultiplied pixels back: the corner outside the
    /// rounded outline is fully transparent (C-74), and the light background inside it is opaque white (C-41).
    #[test]
    fn paints_an_opaque_background_and_a_transparent_corner() {
        use crate::layout::{Item, Model};
        use rpy_core::{Theme, style};
        use rpy_engine::Script;

        let mut renderer = Renderer::new().expect("Direct2D and DirectWrite factories");
        let st = style(Theme::Light, Script::Simplified, None, 0);
        let model = Model {
            items: vec![Item {
                label: "1".to_string(),
                text: "你".to_string(),
            }],
            highlighted: 0,
            has_prev: false,
            has_next: false,
        };
        let widths = renderer.measure(&model, &st, 96).expect("text measurement");
        assert_eq!(widths.len(), 1);
        assert!(
            widths[0].0 > 0 && widths[0].1 > 0,
            "glyphs have advance widths"
        );
        let p = crate::window::plan(model, st, 96, widths);
        renderer.paint(&p).expect("painting one row");

        assert_eq!(
            renderer.pixel(0, 0),
            Some(0),
            "the corner is outside the outline"
        );
        let inside = renderer
            .pixel(3, p.height / 2)
            .expect("a pixel inside the window");
        assert_eq!(inside, 0xFFFF_FFFF, "the background is opaque white");
    }

    #[test]
    fn a_surface_is_reused_for_the_same_size() {
        use crate::layout::{Item, Model};
        use rpy_core::{Theme, style};
        use rpy_engine::Script;

        let mut renderer = Renderer::new().expect("factories");
        let st = style(Theme::Dark, Script::Traditional, None, 0);
        let model = Model {
            items: vec![Item {
                label: "1".to_string(),
                text: "發".to_string(),
            }],
            highlighted: 0,
            has_prev: false,
            has_next: false,
        };
        let widths = renderer.measure(&model, &st, 96).expect("measure");
        let p = crate::window::plan(model, st, 96, widths);
        renderer.paint(&p).expect("first paint");
        let first = renderer
            .surface
            .as_ref()
            .map(|s| s.scratch.bitmap.0 as usize);
        renderer.paint(&p).expect("second paint");
        let second = renderer
            .surface
            .as_ref()
            .map(|s| s.scratch.bitmap.0 as usize);
        assert_eq!(
            first, second,
            "the DIB is reused while the size is unchanged"
        );
    }
}
