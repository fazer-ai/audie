//! The word drawn again on the opaque marker: its font, and whether it lands
//! on the original.
//!
//! The text being read stays selected in its app, and a translucent fill over
//! the selection only muddies it, so the strong marker is opaque and carries the
//! word itself. That works only when the word, set in the app's own font, covers
//! the original. Anywhere else the fill stays translucent.

use audie_user_text::UserText;

use crate::space::{Rect, Scale, Space};

/// The font the app sets a word in, as Accessibility describes it.
#[derive(Debug, Clone, PartialEq)]
pub struct WordFont {
    /// The name the system finds the font by (on macOS, the PostScript name).
    pub name: String,
    /// In points.
    pub size: f64,
    /// Where the app sets the baseline, in points above the bottom of the
    /// word's rectangle, when it is known: Chromium's line box is the
    /// font's rounded ascent over its rounded descent. `None` centers the
    /// text in the rectangle ([`baseline`]).
    pub baseline: Option<f64>,
}

/// The word under the highlight, as the app has it, and its font.
#[derive(Debug, Clone, PartialEq)]
pub struct WordText {
    pub text: UserText,
    pub font: WordFont,
}

/// How far the word set in the app's font may differ in width from the
/// app's rectangle, in points and as a share of the width, and still be
/// drawn over it. Past this the font is not the one on screen (a zoom, a
/// web font the system lacks, letter spacing) or the rectangle holds more
/// than the word, and the redrawn word would sit beside the original.
const FIT_POINTS: f64 = 1.0;
const FIT_SHARE: f64 = 0.04;
/// How much wider than the word the app's rectangle may be. WebKit grows
/// every character's box by a point or two on each side (a 52.4 point
/// word comes back 56 wide in Safari), and the word is centered in it.
/// A rectangle that also holds a space is wider still.
const FIT_SLACK_POINTS: f64 = 4.0;
/// Taller than this many lines of the font, the rectangle holds a word
/// wrapped over two lines.
const ONE_LINE: f64 = 1.75;

/// Whether the word, set in the app's font (`natural` wide, its line
/// `line_height` tall, both in units of the space), lands on the app's `target`
/// rectangle: no wider than it by more than a point (the panel's margin), no
/// narrower than WebKit's padding allows, and one line high. It is then drawn at
/// the font's own size, never scaled, and centered in the rectangle ([`ink_x`]).
pub fn font_fit<S: Space>(natural: f64, line_height: f64, target: Rect<S>, scale: Scale) -> bool {
    let finite = [natural, line_height, target.w, target.h];
    if finite.iter().any(|v| !v.is_finite() || *v <= 0.0) {
        return false;
    }
    let share = target.w * FIT_SHARE;
    let wider = natural - target.w <= scale.of(FIT_POINTS);
    let narrower = target.w - natural <= scale.of(FIT_SLACK_POINTS).max(share);
    wider && narrower && target.h <= line_height * ONE_LINE
}

/// Where the word starts in its rectangle: centered, since WebKit pads
/// both sides of the glyphs alike (and a text view not at all).
pub fn ink_x(natural: f64, target_width: f64) -> f64 {
    (target_width - natural) / 2.0
}

/// What the opaque marker covers: the word's own text, centered in the
/// app's rectangle, never WebKit's padding around it, which would hide
/// the punctuation next to the word.
pub fn ink_box<S: Space>(word: Rect<S>, natural: f64) -> Rect<S> {
    if natural >= word.w {
        return word;
    }
    Rect::new(word.x + ink_x(natural, word.w), word.y, natural, word.h)
}

/// The weight of the system font a private name stands for (`.SFNS-Bold`,
/// `.AppleSystemUIFont`), as `NSFontWeight`. `None` for any other name,
/// and for a style that is not a plain weight (an italic): AppKit's
/// `fontWithName` gives Times New Roman for these names, never the font
/// on screen, so they are rebuilt from the system font or not drawn.
pub fn system_weight(name: &str) -> Option<f64> {
    let rest = name
        .strip_prefix(".SFNS")
        .or_else(|| name.strip_prefix(".AppleSystemUIFont"))?;
    let style = rest.strip_prefix('-').unwrap_or(rest);
    Some(match style {
        "" | "Regular" => 0.0,
        "Ultralight" | "UltraLight" => -0.8,
        "Thin" => -0.6,
        "Light" => -0.4,
        "Medium" => 0.23,
        "Semibold" | "SemiBold" => 0.3,
        "Bold" => 0.4,
        "Heavy" => 0.56,
        "Black" => 0.62,
        _ => return None,
    })
}

/// The baseline of a font in a word's rectangle, from the rectangle's
/// bottom: the text's box (`ascender` over the baseline, `descender`
/// under it, both positive) centered in the rectangle, which is how the
/// line box of a page and of a text view split their spacing.
pub fn baseline(rect_height: f64, ascender: f64, descender: f64) -> f64 {
    (rect_height - (ascender + descender)) / 2.0 + descender
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::space::{AxPoints, Physical};

    #[test]
    fn the_word_is_redrawn_only_when_its_font_lands_on_the_rectangle() {
        let word = |w: f64, h: f64| Rect::<AxPoints>::new(0.0, 0.0, w, h);
        let font_fit = |natural, line, target| font_fit(natural, line, target, Scale::ONE);
        // Same width, or off by rounding: drawn.
        assert!(font_fit(40.0, 15.0, word(40.0, 15.0)));
        assert!(font_fit(39.2, 15.0, word(40.0, 15.0)));
        // A long word gets 4%.
        assert!(font_fit(193.0, 15.0, word(200.0, 15.0)));
        // Safari pads each side by a point or two (measured: 52.4 in 56,
        // 26.9 in 30, 27.1 in 29).
        assert!(font_fit(52.4, 15.9, word(56.0, 16.0)));
        assert!(font_fit(26.9, 15.9, word(30.0, 16.0)));
        // The padding and a space too, a zoomed view, a missing web font:
        // not drawn.
        assert!(!font_fit(26.9, 15.9, word(34.0, 16.0)));
        assert!(!font_fit(40.0, 15.0, word(60.0, 15.0)));
        // Never wider than the rectangle by more than a point, long word
        // or not: the panel has a point of margin.
        assert!(!font_fit(31.5, 15.0, word(30.0, 15.0)));
        assert!(!font_fit(312.0, 15.0, word(300.0, 15.0)));
        // A word wrapped over two lines.
        assert!(!font_fit(40.0, 15.0, word(40.0, 30.0)));
        assert!(!font_fit(0.0, 15.0, word(40.0, 15.0)));
        assert!(!font_fit(f64::NAN, 15.0, word(40.0, 15.0)));
    }

    #[test]
    fn the_word_is_centered_in_the_padded_rectangle() {
        assert!((ink_x(52.4, 56.0) - 1.8).abs() < 1e-9);
        assert_eq!(ink_x(40.0, 40.0), 0.0);
        // The fill covers the text, not the padding.
        let b = ink_box(Rect::<AxPoints>::new(100.0, 10.0, 56.0, 16.0), 52.4);
        assert!((b.x - 101.8).abs() < 1e-9 && (b.w - 52.4).abs() < 1e-9);
        assert_eq!(b.h, 16.0);
        let tight = Rect::<AxPoints>::new(100.0, 10.0, 40.0, 16.0);
        assert_eq!(ink_box(tight, 40.5), tight);
    }

    #[test]
    fn the_system_font_names_map_to_their_weight() {
        assert_eq!(system_weight(".SFNS-Regular"), Some(0.0));
        assert_eq!(system_weight(".AppleSystemUIFont"), Some(0.0));
        assert_eq!(system_weight(".SFNS-Bold"), Some(0.4));
        assert_eq!(system_weight(".SFNS-Semibold"), Some(0.3));
        // An italic is not a weight: not drawn.
        assert_eq!(system_weight(".SFNS-RegularItalic"), None);
        assert_eq!(system_weight("Helvetica"), None);
    }

    #[test]
    fn the_baseline_centers_the_text_box_in_the_rectangle() {
        // Helvetica 12: ascender 9.2, descender 2.8, in a 15 point line.
        let b = baseline(15.0, 9.2, 2.8);
        assert!((b - 4.3).abs() < 1e-9);
        // A rectangle exactly the text box: the baseline is the descender.
        assert!((baseline(12.0, 9.2, 2.8) - 2.8).abs() < 1e-9);
    }

    #[test]
    fn the_slack_around_a_word_grows_with_the_scale() {
        // 7 pixels of padding at 200% are the 3.5 points allowed at 100%.
        let target: Rect<Physical> = Rect::new(0.0, 0.0, 60.0, 32.0);
        assert!(!font_fit(53.0, 32.0, target, Scale::ONE));
        assert!(font_fit(53.0, 32.0, target, Scale::new(2.0)));
        // And so does how much wider than the rectangle the word may be.
        assert!(!font_fit(61.5, 32.0, target, Scale::ONE));
        assert!(font_fit(61.5, 32.0, target, Scale::new(2.0)));
    }

    #[test]
    fn the_word_does_not_print_itself() {
        let word = WordText {
            text: UserText::new("segredo"),
            font: WordFont {
                name: "Menlo-Regular".into(),
                size: 12.0,
                baseline: None,
            },
        };
        assert!(!format!("{word:?}").contains("segredo"));
    }
}
