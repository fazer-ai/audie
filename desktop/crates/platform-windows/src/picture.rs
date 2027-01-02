//! What was taken of the screen, and what is thought of the text found in it.

use audie_platform::picture::{self, Line};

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
    /// To find it on the screen by, with `words` in it.
    pub(crate) fn with_words(&self, words: Vec<picture::Word>) -> picture::Picture {
        let pixels = self.pixels.iter().flat_map(|pixel| {
            let [blue, green, red, _] = pixel.to_le_bytes();
            [red, green, blue, u8::MAX]
        });
        picture::Picture {
            width: self.width,
            height: self.height,
            pixels: pixels.collect(),
            words,
        }
    }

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

/// `lines` of a picture with a margin that was turned by `angle`, where they are in the one without
/// it. What was turned has its words in no place of that one.
pub(crate) fn put_back(mut lines: Vec<Line>, angle: f64) -> Vec<Line> {
    let margin = MARGIN as f64;
    for line in &mut lines {
        line.left -= margin;
        line.top -= margin;
        if angle != 0.0 {
            line.words.clear();
        }
        for word in &mut line.words {
            word.left -= margin;
            word.top -= margin;
        }
    }
    lines
}

/// What the English of Windows makes of "ã", "õ", "ç" and the like. One may be in a name, as in "Müller".
const NOT_ENGLISH: [char; 10] = ['ä', 'å', 'ö', 'ø', 'ü', 'Ä', 'Å', 'Ö', 'Ø', 'Ü'];

/// Picks one of the readings of a picture, each in another language.
#[derive(Default)]
pub(crate) struct Readings {
    doubtful: Option<Vec<Line>>,
}

impl Readings {
    /// Gives the reading back when it is the one. Otherwise the next language is worth a try.
    pub(crate) fn settle(&mut self, tag: &str, lines: Vec<Line>) -> Option<Vec<Line>> {
        if is_misread(tag, &lines) {
            return None;
        }
        // Few words of a table have an accent, so one is enough to ask another language. When that
        // one sees the same letter, it is there.
        let is_doubtful = lines
            .iter()
            .any(|line| line.text.expose().contains(NOT_ENGLISH));
        let is_worse = self.doubtful.is_some() && (is_doubtful || !is_latin(&lines));
        if is_worse || is_doubtful && is_english(tag) {
            self.doubtful.get_or_insert(lines);
            return None;
        }
        Some(lines)
    }

    pub(crate) fn has_doubtful(&self) -> bool {
        self.doubtful.is_some()
    }

    /// What is left when no reading was the one.
    pub(crate) fn into_doubtful(self) -> Option<Vec<Line>> {
        self.doubtful
    }
}

/// A language of another alphabet writes the words of this one with letters that look alike.
fn is_latin(lines: &[Line]) -> bool {
    lines
        .iter()
        .flat_map(|line| line.text.expose().chars())
        .filter(|c| c.is_alphabetic())
        .all(|c| matches!(c, '\0'..='\u{24f}' | '\u{1e00}'..='\u{1eff}'))
}

fn is_english(tag: &str) -> bool {
    tag.split('-')
        .next()
        .is_some_and(|language| language.eq_ignore_ascii_case("en"))
}

/// Whether what knows only the language `tag` read a text in another. Windows does not say so: with
/// only its English, "começou" comes out as "comeqou" and "não" as "näo".
fn is_misread(tag: &str, lines: &[Line]) -> bool {
    let words = || {
        lines
            .iter()
            .flat_map(|line| line.text.expose().split_whitespace())
    };
    let accented = words()
        .filter(|word| word.chars().any(|c| c.is_alphabetic() && !c.is_ascii()))
        .count();
    // One is not enough to tell: "Meet me at the café".
    is_english(tag) && accented > 1 && accented * 100 > words().count() * ACCENTED_IN_ENGLISH
}
