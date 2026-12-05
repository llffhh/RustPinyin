//! C-41 and C-42: the Windows accent colour, read through `UISettings` (the `UI_ViewManagement` API in B.1). A
//! read that fails gives `None`, and the style then uses its built-in default (#0067C0).

use rpy_core::Rgba;
use windows::UI::ViewManagement::{UIColorType, UISettings};

/// The current accent colour, opaque, or None when it cannot be read.
pub fn accent_colour() -> Option<Rgba> {
    let settings = UISettings::new().ok()?;
    let c = settings.GetColorValue(UIColorType::Accent).ok()?;
    Some(Rgba {
        r: c.R,
        g: c.G,
        b: c.B,
        a: 255,
    })
}
