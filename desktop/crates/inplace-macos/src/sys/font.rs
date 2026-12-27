//! Fonts by name. AppKit's fonts and the drawing of strings work on any thread.
#![allow(unsafe_code, reason = "the attributes of a text are untyped")]

use audie_inplace::color::Rgba;
use audie_inplace::ink::system_weight;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSColor, NSFont, NSFontAttributeName, NSForegroundColorAttributeName, NSStringDrawing,
};
use objc2_foundation::{NSAttributedStringKey, NSDictionary, NSString};

pub(super) type Attributes = NSDictionary<NSAttributedStringKey, AnyObject>;

/// The font with this PostScript name, and no other in its place.
///
/// A text in the system font has a private name (`.SFNS-Regular`), for which AppKit gives Times New
/// Roman. That one is made from the system font at the same weight.
pub(super) fn named(name: &str, size: f64) -> Option<Retained<NSFont>> {
    if name.starts_with('.') {
        return system_weight(name).map(|weight| NSFont::systemFontOfSize_weight(size, weight));
    }
    NSFont::fontWithName_size(&NSString::from_str(name), size)
        .filter(|font| font.fontName().to_string().eq_ignore_ascii_case(name))
}

pub(super) fn attributes(font: &NSFont, color: Rgba) -> Retained<Attributes> {
    let color = NSColor::colorWithSRGBRed_green_blue_alpha(color.r, color.g, color.b, color.a);
    // SAFETY: a constant of the framework, set before any code of ours runs.
    let font_key = unsafe { NSFontAttributeName };
    // SAFETY: as above.
    let color_key = unsafe { NSForegroundColorAttributeName };
    NSDictionary::from_slices(
        &[font_key, color_key],
        &[font.as_ref(), (*color).as_ref()] as &[&AnyObject],
    )
}

/// How wide a text is with `attributes`, made by [`attributes`].
pub(super) fn width(text: &str, attributes: &Attributes) -> f64 {
    // SAFETY: a font and a color, each under its key.
    unsafe { NSString::from_str(text).sizeWithAttributes(Some(attributes)) }.width
}
