//! The font of a text, as accessibility describes it: under `AXFont`, a dictionary with the size
//! and, in most apps, the name. Chromium gives no name, only whether it is bold or italic.

use objc2_core_foundation::{
    CFAttributedString, CFBoolean, CFDictionary, CFNumber, CFRange, CFRetained, CFString, CFType,
};

use crate::host::RunFont;

type Description = CFDictionary<CFString, CFType>;

pub(super) fn run_font(text: &CFAttributedString) -> Option<RunFont> {
    let whole = CFRange::new(0, text.length());
    if whole.length < 1 {
        return None;
    }
    let mut run = CFRange::new(0, 0);
    // Only the font has to be one through the text: a color or a spelling mark that starts in the
    // middle of the word does not change it.
    // SAFETY: the text has a first character, the range is all of it, and the pointer is to a live
    // local of the right type.
    let font = unsafe {
        text.attribute_and_longest_effective_range(
            0,
            Some(&CFString::from_static_str("AXFont")),
            whole,
            &raw mut run,
        )
    }?;
    if run.length < whole.length {
        return None;
    }
    let font = font.downcast::<CFDictionary>().ok()?;
    // SAFETY: accessibility describes a font by names, with Core Foundation objects under them.
    let font = unsafe { CFRetained::cast_unchecked::<Description>(font) };
    let size = number(&font, "AXFontSize")?;
    if !size.is_finite() || size <= 0.0 {
        return None;
    }
    let name = value::<CFString>(&font, "AXFontName").map(|name| name.to_string());
    Some(RunFont {
        name: name.filter(|name| !name.is_empty()),
        size,
        bold: flag(&font, "AXFontBold"),
        italic: flag(&font, "AXFontItalic"),
    })
}

fn value<T: objc2_core_foundation::ConcreteType>(
    font: &Description,
    key: &'static str,
) -> Option<CFRetained<T>> {
    font.get(&CFString::from_static_str(key))?.downcast().ok()
}

fn number(font: &Description, key: &'static str) -> Option<f64> {
    value::<CFNumber>(font, key)?.as_f64()
}

/// Some apps say it with a number.
fn flag(font: &Description, key: &'static str) -> bool {
    value::<CFBoolean>(font, key).is_some_and(|flag| flag.as_bool())
        || number(font, key).is_some_and(|flag| flag != 0.0)
}

#[cfg(test)]
mod tests {
    use objc2_core_foundation::CFMutableAttributedString;

    use super::*;

    fn text(
        content: &str,
        fonts: &[(isize, isize, &Description)],
    ) -> CFRetained<CFAttributedString> {
        let text = CFMutableAttributedString::new(None, 0).unwrap();
        // SAFETY: an insertion at the start of an empty text.
        unsafe {
            CFMutableAttributedString::replace_string(
                Some(&text),
                CFRange::new(0, 0),
                Some(&CFString::from_str(content)),
            );
        }
        for (location, length, font) in fonts {
            let range = CFRange::new(*location, *length);
            let font: &CFType = font;
            // SAFETY: the callers give ranges inside the text.
            unsafe {
                CFMutableAttributedString::set_attribute(
                    Some(&text),
                    range,
                    Some(&CFString::from_static_str("AXFont")),
                    Some(font),
                );
            }
        }
        CFRetained::<CFAttributedString>::from(&**text)
    }

    fn font(values: &[(&'static str, &CFType)]) -> CFRetained<Description> {
        let keys: Vec<_> = values
            .iter()
            .map(|(key, _)| CFString::from_static_str(key))
            .collect();
        let keys: Vec<&CFString> = keys.iter().map(|key| &**key).collect();
        let values: Vec<&CFType> = values.iter().map(|(_, value)| *value).collect();
        CFDictionary::from_slices(&keys, &values)
    }

    #[test]
    fn a_named_font_is_read() {
        let name = CFString::from_static_str("Georgia-Bold");
        let size = CFNumber::new_f64(18.0);
        let font = font(&[("AXFontName", &name), ("AXFontSize", &size)]);
        let found = run_font(&text("palavra", &[(0, 7, &font)])).unwrap();
        assert_eq!(found.name.as_deref(), Some("Georgia-Bold"));
        assert_eq!(found.size, 18.0);
        assert!(!found.bold && !found.italic);
    }

    #[test]
    fn chromium_says_how_the_font_looks_and_not_its_name() {
        let size = CFNumber::new_f64(16.0);
        let (yes, one) = (CFBoolean::new(true), CFNumber::new_i32(1));
        let empty = CFString::from_static_str("");
        let font = font(&[
            ("AXFontSize", &size),
            ("AXFontBold", yes),
            ("AXFontItalic", &one),
            ("AXFontName", &empty),
        ]);
        let found = run_font(&text("palavra", &[(0, 7, &font)])).unwrap();
        assert_eq!(found.name, None);
        assert!(found.bold && found.italic);
    }

    #[test]
    fn a_text_in_two_fonts_has_none() {
        let (small, large) = (CFNumber::new_f64(12.0), CFNumber::new_f64(18.0));
        let small = font(&[("AXFontSize", &small)]);
        let large = font(&[("AXFontSize", &large)]);
        let halves = [(0, 3, &*small), (3, 4, &*large)];
        assert_eq!(run_font(&text("palavra", &halves)), None);
        // Neither has one with no font over a part of it, no text, or a size of nothing.
        assert_eq!(run_font(&text("palavra", &[(0, 3, &small)])), None);
        assert_eq!(run_font(&text("", &[])), None);
        let zero = CFNumber::new_f64(0.0);
        let zero = font(&[("AXFontSize", &zero)]);
        assert_eq!(run_font(&text("x", &[(0, 1, &zero)])), None);
    }
}
