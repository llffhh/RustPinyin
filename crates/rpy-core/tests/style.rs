//! Unit tests for the built-in style (C-41, INV-19): one look with light and dark themes, the accent colour with its
//! default, the highlight text chosen for contrast, the script font, and the font size default.

use rpy_core::{Rgba, Theme, contrast_ratio, style};
use rpy_engine::Script;

const DEFAULT_BLUE: Rgba = Rgba {
    r: 0x00,
    g: 0x67,
    b: 0xC0,
    a: 0xFF,
};
const WHITE: Rgba = Rgba {
    r: 0xFF,
    g: 0xFF,
    b: 0xFF,
    a: 0xFF,
};
const BLACK: Rgba = Rgba {
    r: 0x00,
    g: 0x00,
    b: 0x00,
    a: 0xFF,
};

#[test]
fn light_and_dark_themes_have_opposite_backgrounds_and_the_same_geometry() {
    let light = style(Theme::Light, Script::Simplified, None, 0);
    let dark = style(Theme::Dark, Script::Simplified, None, 0);
    assert_ne!(light.background, dark.background);
    assert!(light.text.r < 0x80, "light theme uses dark text");
    assert!(dark.text.r > 0x80, "dark theme uses light text");
    assert_eq!(light.corner_radius_dip, dark.corner_radius_dip);
    assert_eq!(light.padding_h_dip, dark.padding_h_dip);
    assert_eq!(light.candidate_spacing_dip, dark.candidate_spacing_dip);
    assert_eq!(light.font_family, dark.font_family);
}

#[test]
fn without_a_windows_accent_the_default_blue_is_the_highlight() {
    let s = style(Theme::Light, Script::Simplified, None, 0);
    assert_eq!(s.highlight_background, DEFAULT_BLUE);
}

#[test]
fn a_windows_accent_colour_becomes_the_highlight() {
    let accent = Rgba {
        r: 0x10,
        g: 0x7C,
        b: 0x10,
        a: 0xFF,
    };
    let s = style(Theme::Dark, Script::Simplified, Some(accent), 0);
    assert_eq!(s.highlight_background, accent);
}

#[test]
fn the_highlight_text_is_white_on_the_dark_default_and_black_on_a_light_accent() {
    let dark_default = style(Theme::Light, Script::Simplified, None, 0);
    assert_eq!(dark_default.highlight_text, WHITE);
    assert!(
        contrast_ratio(
            dark_default.highlight_text,
            dark_default.highlight_background
        ) >= 4.5
    );

    let light_accent = Rgba {
        r: 0xFF,
        g: 0xD8,
        b: 0x00,
        a: 0xFF,
    };
    let s = style(Theme::Light, Script::Simplified, Some(light_accent), 0);
    assert_eq!(s.highlight_text, BLACK);
    assert!(contrast_ratio(s.highlight_text, s.highlight_background) >= 4.5);
}

#[test]
fn the_script_selects_the_font_family() {
    assert_eq!(
        style(Theme::Light, Script::Simplified, None, 0).font_family,
        "Microsoft YaHei UI"
    );
    assert_eq!(
        style(Theme::Light, Script::Traditional, None, 0).font_family,
        "Microsoft JhengHei UI"
    );
}

#[test]
fn a_zero_font_size_means_the_default_twelve_points() {
    assert_eq!(
        style(Theme::Light, Script::Simplified, None, 0).font_size_pt,
        12.0
    );
    assert_eq!(
        style(Theme::Light, Script::Simplified, None, 16).font_size_pt,
        16.0
    );
}
