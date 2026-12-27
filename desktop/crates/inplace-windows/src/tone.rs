//! Whether the text is in a dark or a light app.

use audie_inplace::palette::Appearance;

use crate::host::{Desktop, Passage, TextColors};
use crate::locate::Located;

/// How far apart the brightness of the text and of what is behind it are, from 0 to 255, for their
/// colors to be believed. WPF calls every background black, and a rich edit calls its text white.
const APART: i32 = 80;

/// By the colors of the text, then by the frame of its window, then by the system.
pub(crate) fn appearance<D: Desktop>(desktop: &D, located: &Located<D::Element>) -> Appearance {
    let dark = located
        .selection
        .colors()
        .and_then(is_dark)
        .or_else(|| desktop.dark_window(located.window))
        .unwrap_or_else(|| desktop.dark_system());
    named(dark)
}

pub(crate) fn named(dark: bool) -> Appearance {
    if dark {
        Appearance::Dark
    } else {
        Appearance::Light
    }
}

/// Light text is on something dark. `None` when the two are too close to be true.
fn is_dark(colors: TextColors) -> Option<bool> {
    let apart = brightness(colors.ink) - brightness(colors.paper);
    (apart.abs() >= APART).then_some(apart > 0)
}

/// Of a `0x00bbggrr`, from 0 to 255.
fn brightness(color: u32) -> i32 {
    let [red, green, blue, _] = color.to_le_bytes().map(i32::from);
    (red * 299 + green * 587 + blue * 114) / 1000
}
