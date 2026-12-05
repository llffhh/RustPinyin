//! Acceptance tests: the built-in candidate style and the contrast check.
//! Covers C-41, INV-19. Portable.

use proptest::prelude::*;
use rpy_core::{Rgba, Style, Theme, contrast_ratio, style};
use rpy_engine::Script;

fn hex(v: u32) -> Rgba {
    Rgba {
        r: (v >> 16) as u8,
        g: (v >> 8) as u8,
        b: v as u8,
        a: 255,
    }
}

fn rgb(c: Rgba) -> (u8, u8, u8) {
    (c.r, c.g, c.b)
}

/// Reference WCAG 2.x contrast ratio.
fn wcag(a: Rgba, b: Rgba) -> f64 {
    fn lin(c: u8) -> f64 {
        let s = c as f64 / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    }
    fn lum(c: Rgba) -> f64 {
        0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
    }
    let (x, y) = (lum(a), lum(b));
    let (hi, lo) = if x > y { (x, y) } else { (y, x) };
    (hi + 0.05) / (lo + 0.05)
}

fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-4
}

fn all_styles() -> Vec<Style> {
    let mut v = Vec::new();
    for theme in [Theme::Light, Theme::Dark] {
        for script in [Script::Simplified, Script::Traditional] {
            for accent in [None, Some(hex(0x0067C0)), Some(hex(0xFFD800))] {
                for size in [0u8, 9, 16, 24] {
                    v.push(style(theme, script, accent, size));
                }
            }
        }
    }
    v
}

#[test]
fn c41_light_theme_colours() {
    let s = style(Theme::Light, Script::Simplified, None, 0);
    assert_eq!(rgb(s.background), (0xFF, 0xFF, 0xFF), "C-41: light background #FFFFFF");
    assert_eq!(rgb(s.border), (0xD1, 0xD1, 0xD1), "C-41: light border #D1D1D1");
    assert_eq!(rgb(s.text), (0x1B, 0x1B, 0x1B), "C-41: light text #1B1B1B");
    assert_eq!(rgb(s.index), (0x6E, 0x6E, 0x6E), "C-41: light labels #6E6E6E");
    assert_eq!(rgb(s.arrow), (0x6E, 0x6E, 0x6E), "C-41: light arrows #6E6E6E");
}

#[test]
fn c41_dark_theme_colours() {
    let s = style(Theme::Dark, Script::Simplified, None, 0);
    assert_eq!(rgb(s.background), (0x2B, 0x2B, 0x2B), "C-41: dark background #2B2B2B");
    assert_eq!(rgb(s.border), (0x45, 0x45, 0x45), "C-41: dark border #454545");
    assert_eq!(rgb(s.text), (0xF2, 0xF2, 0xF2), "C-41: dark text #F2F2F2");
    assert_eq!(rgb(s.index), (0xA6, 0xA6, 0xA6), "C-41: dark labels #A6A6A6");
    assert_eq!(rgb(s.arrow), (0xA6, 0xA6, 0xA6), "C-41: dark arrows #A6A6A6");
}

#[test]
fn c41_highlight_colours() {
    for theme in [Theme::Light, Theme::Dark] {
        let s = style(theme, Script::Simplified, None, 0);
        assert_eq!(
            rgb(s.highlight_background),
            (0x00, 0x67, 0xC0),
            "C-41: default accent #0067C0"
        );
        assert_eq!(rgb(s.highlight_text), (0xFF, 0xFF, 0xFF), "C-41: white text on #0067C0");
        let s = style(theme, Script::Simplified, Some(hex(0xFFD800)), 0);
        assert_eq!(
            rgb(s.highlight_background),
            (0xFF, 0xD8, 0x00),
            "C-41: the accent passed in"
        );
        assert_eq!(
            rgb(s.highlight_text),
            (0x00, 0x00, 0x00),
            "C-41: black text when it gives the higher contrast"
        );
        let s = style(theme, Script::Simplified, Some(hex(0x8E0000)), 0);
        assert_eq!(rgb(s.highlight_text), (0xFF, 0xFF, 0xFF));
    }
}

#[test]
fn c41_metrics_and_shape() {
    for s in all_styles() {
        assert!(close(s.corner_radius_dip, 8.0), "C-41: corner radius 8 DIP");
        assert!(close(s.highlight_radius_dip, 4.0), "C-41: highlight radius 4 DIP");
        assert!(close(s.padding_h_dip, 10.0), "C-41: padding 10 DIP horizontal");
        assert!(close(s.padding_v_dip, 6.0), "C-41: padding 6 DIP vertical");
        assert!(close(s.candidate_spacing_dip, 14.0), "C-41: candidate spacing 14 DIP");
        assert!(close(s.label_gap_dip, 4.0), "C-41: label gap 4 DIP");
        assert!(close(s.border_width_dip, 1.0), "C-41: 1 DIP border");
        assert!(s.shadow, "C-41: a subtle shadow");
        assert!(close(s.label_size_ratio, 0.85), "C-41: labels at 0.85x");
    }
}

#[test]
fn c41_font() {
    assert_eq!(
        style(Theme::Light, Script::Simplified, None, 0).font_family,
        "Microsoft YaHei UI",
        "C-41: Simplified font"
    );
    assert_eq!(
        style(Theme::Dark, Script::Traditional, None, 0).font_family,
        "Microsoft JhengHei UI",
        "C-41: Traditional font"
    );
    assert!(
        close(style(Theme::Light, Script::Simplified, None, 0).font_size_pt, 12.0),
        "C-41: default size 12 pt"
    );
    assert!(
        close(style(Theme::Light, Script::Simplified, None, 16).font_size_pt, 16.0),
        "C-41: font_size_pt when non-zero"
    );
    assert!(close(
        style(Theme::Dark, Script::Traditional, None, 9).font_size_pt,
        9.0
    ));
}

#[test]
fn c41_contrast_ratio_is_wcag() {
    let w = hex(0xFFFFFF);
    let b = hex(0x000000);
    assert!((contrast_ratio(w, b) - 21.0).abs() < 0.01, "C-41: white/black is 21:1");
    assert!((contrast_ratio(b, w) - 21.0).abs() < 0.01, "symmetric");
    assert!((contrast_ratio(w, w) - 1.0).abs() < 0.001, "same colour is 1:1");
    for (x, y) in [
        (0x0067C0, 0xFFFFFF),
        (0x6E6E6E, 0xFFFFFF),
        (0xA6A6A6, 0x2B2B2B),
        (0x123456, 0xFEDCBA),
    ] {
        let got = contrast_ratio(hex(x), hex(y)) as f64;
        assert!(
            (got - wcag(hex(x), hex(y))).abs() < 0.01,
            "C-41: WCAG ratio for {x:06X}/{y:06X}"
        );
    }
}

#[test]
fn inv19_theme_contrast() {
    for s in all_styles() {
        assert!(wcag(s.text, s.background) >= 7.0, "INV-19: text/background >= 7.0");
        assert!(wcag(s.index, s.background) >= 4.5, "INV-19: index/background >= 4.5");
        assert!(contrast_ratio(s.text, s.background) >= 7.0);
        assert!(contrast_ratio(s.index, s.background) >= 4.5);
    }
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, .. ProptestConfig::default() })]

    /// INV-19: for every accent, highlight text is white or black, whichever has the higher contrast
    /// (so it reaches 4.5 whenever either choice does).
    #[test]
    fn inv19_highlight_contrast(r in any::<u8>(), g in any::<u8>(), b in any::<u8>(), dark in any::<bool>(), trad in any::<bool>()) {
        let accent = Rgba { r, g, b, a: 255 };
        let theme = if dark { Theme::Dark } else { Theme::Light };
        let script = if trad { Script::Traditional } else { Script::Simplified };
        let s = style(theme, script, Some(accent), 0);
        prop_assert_eq!(rgb(s.highlight_background), (r, g, b), "C-41: highlight background is the accent");
        let t = rgb(s.highlight_text);
        prop_assert!(t == (255, 255, 255) || t == (0, 0, 0), "C-41: highlight text is white or black");
        let w = wcag(hex(0xFFFFFF), accent);
        let k = wcag(hex(0x000000), accent);
        let got = wcag(s.highlight_text, accent);
        prop_assert!(got + 1e-9 >= w.max(k) - 0.01, "INV-19: the higher-contrast choice ({} vs best {})", got, w.max(k));
        if w.max(k) >= 4.5 {
            prop_assert!(got >= 4.5, "INV-19: >= 4.5 when reachable");
        }
    }
}
