//! What was taken of the screen, and what is thought of the text found in it.

use audie_platform::picture::Line;

/// Rows from the top, a number for each pixel, with the blue in the low byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Picture {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u32>,
}

/// Windows refuses a picture of a single word, and misses letters that touch the edge.
const MARGIN: usize = 16;

/// More words than this out of a hundred with an accent, and the text is not in English.
const ACCENTED_IN_ENGLISH: usize = 5;

impl Picture {
    /// With a margin in the color of its corner.
    pub(crate) fn with_margin(&self) -> Self {
        let width = self.width + 2 * MARGIN;
        let height = self.height + 2 * MARGIN;
        let color = self.pixels.first().copied().unwrap_or_default();
        let mut pixels = vec![color; width * height];
        if self.width > 0 {
            let rows = pixels.chunks_exact_mut(width).skip(MARGIN);
            for (to, from) in rows.zip(self.pixels.chunks_exact(self.width)) {
                to[MARGIN..MARGIN + self.width].copy_from_slice(from);
            }
        }
        Self {
            width,
            height,
            pixels,
        }
    }
}

/// Whether what knows only the language `tag` read a text in another. Windows does not say so: with
/// only its English, "começou" comes out as "comeqou" and "não" as "näo".
pub(crate) fn is_misread(tag: &str, lines: &[Line]) -> bool {
    let is_english = tag
        .split('-')
        .next()
        .is_some_and(|language| language.eq_ignore_ascii_case("en"));
    let words = || {
        lines
            .iter()
            .flat_map(|line| line.text.expose().split_whitespace())
    };
    let accented = words()
        .filter(|word| word.chars().any(|c| c.is_alphabetic() && !c.is_ascii()))
        .count();
    // One is not enough to tell: "Meet me at the café".
    is_english && accented > 1 && accented * 100 > words().count() * ACCENTED_IN_ENGLISH
}
