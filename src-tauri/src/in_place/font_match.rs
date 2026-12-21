//! Which installed font a Chromium page set a word in.
//!
//! Chromium describes a word's font to Accessibility by its size, bold and
//! italic only: `AXFont` carries no `AXFontName` and no family, so the
//! strong marker, which draws the word again in the app's font, has nothing
//! to draw it in. The font is found instead by setting words of the
//! selection in the installed fonts and keeping the one whose widths and
//! line height land on the rectangles Chromium gives for them.
//!
//! Chromium's rectangles are whole points, grown outward from the text, and
//! its line box is the font's ascent and descent rounded each, so a font
//! that is the one on screen sets every word at most a point wider than its
//! rectangle and under three points narrower, on a line box of the same
//! height. Over a few dozen words that leaves one family, or a few with the
//! same metrics, of which the one closest in height wins. A font the system
//! does not have (a web font) matches nothing, and the word keeps the
//! translucent marker.
//!
//! Platform-neutral: the macOS side measures the words in each font (see
//! `macos::font_guess`).

/// How much wider than Chromium's rectangle a word set in the font on
/// screen can be: its rectangle is the text's, rounded out to whole points.
pub const MATCH_WIDER: f64 = 1.0;
/// How much narrower: up to a point of rounding on each side, and a half
/// point more for a glyph that overhangs its advance.
pub const MATCH_NARROWER: f64 = 2.5;
/// How far the line box Chromium gives a font may be from the one worked
/// out here ([`chromium_height`]): its rectangles are rounded out.
pub const MATCH_HEIGHT: f64 = 1.0;

/// Fewer words of a style than this in the selection (a bold word, an
/// italic one) are too few to pick a font from all the installed ones: the
/// style is then set in the family the rest of the selection is in, or not
/// redrawn.
pub const MIN_SAMPLES: usize = 3;

/// A word as Chromium places it: its rectangle's width and height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seen {
    pub w: f64,
    pub h: f64,
}

/// The same word set in a candidate font: its advance, and the line box
/// Chromium would give that font ([`chromium_height`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Set {
    pub w: f64,
    pub h: f64,
}

/// Whether a word set in a font lands on the rectangle Chromium gave it.
pub fn fits(set: Set, seen: Seen) -> bool {
    let all = [set.w, set.h, seen.w, seen.h];
    if all.iter().any(|v| !v.is_finite() || *v <= 0.0) {
        return false;
    }
    set.w - seen.w <= MATCH_WIDER
        && seen.w - set.w <= MATCH_NARROWER
        && (set.h - seen.h).abs() <= MATCH_HEIGHT
}

/// Families whose ascent Blink grows by 15% of the line, to match the
/// vertical metrics of their Windows counterparts.
const GROWN_ASCENT: &[&str] = &["Times", "Helvetica", "Courier"];

/// The ascent Chromium gives a font: rounded, and grown for the families
/// Blink adjusts ([`GROWN_ASCENT`]).
pub fn chromium_ascent(ascent: f64, descent: f64, family: &str) -> f64 {
    let (a, d) = (ascent.round(), descent.round());
    if GROWN_ASCENT.contains(&family) {
        a + ((a + d) * 0.15).round()
    } else {
        a
    }
}

/// The height of the line box Chromium gives text in a font of this
/// `ascent` and `descent` (positive, in points): each rounded, with the
/// ascent grown for the families Blink adjusts.
pub fn chromium_height(ascent: f64, descent: f64, family: &str) -> f64 {
    chromium_ascent(ascent, descent, family) + descent.round()
}

/// A candidate font, scored over the words of one style.
#[derive(Debug, Clone, PartialEq)]
pub struct Scored {
    /// PostScript name, which the panel draws the word in.
    pub name: String,
    pub family: String,
    /// How many of the style's words it lands on.
    pub score: usize,
    /// How far, on average, its line box is from the words' rectangles.
    pub height_error: f64,
    /// Its place in the list of fonts tried: the browsers' defaults and
    /// the common web fonts first.
    pub order: usize,
    /// Monospaced: its widths are its own, so a single word that lands on
    /// it is evidence enough (inline code in a proportional page).
    pub fixed: bool,
}

/// How many of a style's words a font other than the selection's family
/// must land on to be drawn in: one short word fits many fonts by chance.
pub const MIN_SUPPORT: usize = 2;

/// Whether a candidate's score makes it the family most of the selection
/// is in: it lands on at least half of the words of the largest style.
pub fn is_body(best: &Scored, samples: usize) -> bool {
    samples >= MIN_SAMPLES && best.score * 2 >= samples
}

/// Puts the candidates in the order they are tried for a word: the most
/// words matched first, then the closest line height (which tells apart
/// fonts of the same widths, such as Arial and Helvetica, or the monospaced
/// ones), then the family the rest of the selection is in, then the list's
/// own order.
pub fn rank(candidates: &mut [Scored], body: Option<&str>) {
    candidates.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then(a.height_error.total_cmp(&b.height_error))
            .then_with(|| {
                let in_body = |s: &Scored| body.is_some_and(|f| s.family == f);
                in_body(b).cmp(&in_body(a))
            })
            .then(a.order.cmp(&b.order))
    });
}

/// The candidates a style with `samples` words may be set in: the family
/// the rest of the selection is in, and, when the style has enough words
/// to tell fonts apart, any font that lands on more than one of them (or a
/// monospaced one). A font that matched a single word by chance, on a page
/// in a web font the system lacks, is never drawn.
pub fn allowed<'a>(
    candidates: &'a [Scored],
    samples: usize,
    body: Option<&'a str>,
) -> impl Iterator<Item = &'a Scored> + 'a {
    candidates.iter().filter(move |c| {
        body.is_some_and(|f| c.family == f)
            || (samples >= MIN_SAMPLES && (c.score >= MIN_SUPPORT || c.fixed))
    })
}

/// How many words of the selection are set in the fonts to find the one a
/// style is in.
pub const SAMPLE_WORDS: usize = 40;

/// Words longer than this (a URL) are not sampled: one wraps more often
/// than it fits on a line.
const MAX_SAMPLE_LEN: u32 = 40;

/// The words of the selection to sample, as UTF-16 ranges split at
/// whitespace, without the punctuation around them (a comma after an
/// italic word is not in italic): from the one at or after `from` on, then
/// those before it, at most [`SAMPLE_WORDS`].
pub fn sample_ranges(text: &str, from: u32) -> Vec<std::ops::Range<u32>> {
    let mut words = Vec::new();
    // The current word: where it starts, and where its last letter or
    // digit ends.
    let mut word: Option<(u32, u32)> = None;
    let mut at = 0u32;
    for c in text.chars() {
        let next = at + c.len_utf16() as u32;
        if c.is_whitespace() {
            if let Some((s, e)) = word.take() {
                words.push(s..e);
            }
        } else if c.is_alphanumeric() {
            word = Some(word.map_or((at, next), |(s, _)| (s, next)));
        }
        at = next;
    }
    if let Some((s, e)) = word {
        words.push(s..e);
    }
    words.retain(|w| w.end - w.start <= MAX_SAMPLE_LEN);
    let split = words.partition_point(|w| w.end <= from);
    let (before, after) = words.split_at(split);
    after
        .iter()
        .chain(before.iter())
        .take(SAMPLE_WORDS)
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(w: f64, h: f64) -> Seen {
        Seen { w, h }
    }

    fn set(w: f64, h: f64) -> Set {
        Set { w, h }
    }

    fn scored(family: &str, score: usize, height_error: f64, order: usize) -> Scored {
        Scored {
            name: family.to_string(),
            family: family.to_string(),
            score,
            height_error,
            order,
            fixed: false,
        }
    }

    #[test]
    fn the_words_sampled_start_at_the_word_being_read() {
        // "ação" is 4 UTF-16 units, the emoji 2 and not a word.
        let text = "um ação \u{1F642} fim";
        assert_eq!(sample_ranges(text, 0), [0..2, 3..7, 11..14]);
        // From the third word on, then the ones before it.
        assert_eq!(sample_ranges(text, 8), [11..14, 0..2, 3..7]);
        // From inside a word: that word first.
        assert_eq!(sample_ranges(text, 4)[0], 3..7);
    }

    #[test]
    fn the_punctuation_around_a_sampled_word_is_left_out() {
        // A comma after an italic word, quotes and brackets around one.
        let text = "um itálico, \"dito\" (2026) e-mail";
        assert_eq!(
            sample_ranges(text, 0),
            [0..2, 3..10, 13..17, 20..24, 26..32]
        );
    }

    #[test]
    fn at_most_forty_words_are_sampled_and_no_long_ones() {
        let text = format!("{} {}", "palavra ".repeat(60), "x".repeat(41));
        let words = sample_ranges(&text, 0);
        assert_eq!(words.len(), SAMPLE_WORDS);
        assert!(words.iter().all(|w| w.end - w.start == 7));
    }

    #[test]
    fn a_word_fits_within_the_rounding_of_its_rectangle() {
        // Georgia 20 sets "palavra" 65.5 wide, Chromium gives 67 by 23.
        assert!(fits(set(65.5, 23.0), seen(67.0, 23.0)));
        // A point wider than the rectangle still lands on it.
        assert!(fits(set(68.0, 23.0), seen(67.0, 23.0)));
        // More than a point wider, or three narrower, is another font.
        assert!(!fits(set(68.2, 23.0), seen(67.0, 23.0)));
        assert!(!fits(set(64.0, 23.0), seen(67.0, 23.0)));
        // The same width on a line box two points off is another font.
        assert!(!fits(set(65.5, 21.0), seen(67.0, 23.0)));
    }

    #[test]
    fn an_empty_or_broken_rectangle_fits_nothing() {
        // Chromium gives an emoji a rectangle with no width.
        assert!(!fits(set(20.0, 23.0), seen(0.0, 23.0)));
        assert!(!fits(set(f64::NAN, 23.0), seen(20.0, 23.0)));
        assert!(!fits(set(20.0, 23.0), seen(20.0, f64::INFINITY)));
    }

    #[test]
    fn the_line_box_rounds_ascent_and_descent_each() {
        // Measured in Chrome: Georgia 16 (14.67 over, 3.51 under) is 19
        // high, Arial 16 (14.48, 3.39) is 17.
        assert_eq!(chromium_height(14.67, 3.51, "Georgia"), 19.0);
        assert_eq!(chromium_height(14.48, 3.39, "Arial"), 17.0);
        // Menlo 18 (16.71, 4.25) is 21.
        assert_eq!(chromium_height(16.71, 4.25, "Menlo"), 21.0);
    }

    #[test]
    fn times_helvetica_and_courier_get_a_taller_ascent() {
        // Measured in Chrome: Times 16 (12, 4) is 18 high, Times 18
        // (13.5, 4.5) is 22, Helvetica 18 (13.86, 4.14) is 21.
        assert_eq!(chromium_height(12.0, 4.0, "Times"), 18.0);
        assert_eq!(chromium_height(13.5, 4.5, "Times"), 22.0);
        assert_eq!(chromium_height(13.86, 4.14, "Helvetica"), 21.0);
        assert_eq!(chromium_ascent(12.0, 4.0, "Times"), 14.0);
        // Times New Roman is not one of them.
        assert_eq!(chromium_height(14.26, 3.46, "Times New Roman"), 17.0);
    }

    #[test]
    fn the_font_matching_most_words_comes_first() {
        let mut c = vec![
            scored("Palatino", 18, 0.0, 15),
            scored("Georgia", 48, 0.2, 3),
            scored("Menlo", 2, 0.0, 9),
        ];
        rank(&mut c, None);
        let order: Vec<_> = c.iter().map(|s| s.family.as_str()).collect();
        assert_eq!(order, ["Georgia", "Palatino", "Menlo"]);
    }

    #[test]
    fn fonts_of_the_same_widths_are_told_apart_by_line_height() {
        // Arial and Helvetica share their widths: an Arial page gives a
        // 17 point line at 16, Helvetica's would be 18.
        let mut c = vec![scored("Helvetica", 48, 0.9, 1), scored("Arial", 48, 0.0, 4)];
        rank(&mut c, None);
        assert_eq!(c[0].family, "Arial");
    }

    #[test]
    fn a_tie_goes_to_the_selections_family_then_the_list() {
        let mut c = vec![
            scored("Trebuchet MS", 1, 0.0, 14),
            scored("Georgia", 1, 0.0, 3),
        ];
        rank(&mut c, Some("Trebuchet MS"));
        assert_eq!(c[0].family, "Trebuchet MS");
        rank(&mut c, None);
        assert_eq!(c[0].family, "Georgia");
    }

    #[test]
    fn a_style_with_few_words_is_set_only_in_the_selections_family() {
        let c = vec![scored("Times", 1, 0.0, 0), scored("Georgia", 1, 0.0, 3)];
        let one: Vec<_> = allowed(&c, 1, Some("Georgia")).map(|s| &s.family).collect();
        assert_eq!(one, ["Georgia"]);
        // With no family for the rest, a lone word is not redrawn.
        assert_eq!(allowed(&c, 1, None).count(), 0);
        // With enough words, a font that lands on one of them only is
        // still not drawn, unless it is monospaced.
        assert_eq!(allowed(&c, MIN_SAMPLES, None).count(), 0);
        let mut menlo = scored("Menlo", 1, 0.0, 7);
        menlo.fixed = true;
        let c = vec![
            scored("Times", 2, 0.0, 0),
            menlo,
            scored("Georgia", 1, 0.0, 3),
        ];
        let many: Vec<_> = allowed(&c, MIN_SAMPLES, None).map(|s| &s.family).collect();
        assert_eq!(many, ["Times", "Menlo"]);
    }

    #[test]
    fn the_body_family_needs_half_the_words() {
        assert!(is_body(&scored("Georgia", 20, 0.0, 3), 40));
        // A font matching one short word out of forty (a page in a web
        // font the system lacks) is not the selection's family.
        assert!(!is_body(&scored("Georgia", 1, 0.0, 3), 40));
        // Nor is any font over too few words.
        assert!(!is_body(&scored("Georgia", 2, 0.0, 3), 2));
    }
}
