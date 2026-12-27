//! The text that is read, against the text the app holds.
//!
//! The two come by different ways (a copy, UI Automation) and differ in spaces: Chromium gives one
//! line break between paragraphs where the copy has two, Firefox gives none, and a terminal fills
//! every line with spaces. So the letters have to be the same and the spaces do not count.

use std::ops::Range;

/// The longest number a list item can have.
const MARKER_DIGITS: usize = 4;

/// A character of the text that is read, in the text of the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Letter {
    /// Where it starts in the text that is read, in UTF-16.
    read: u32,
    /// Where it starts in the text of the app, in bytes.
    app: usize,
    len: usize,
}

/// The text of the app, with where each letter that is read is in it.
pub(crate) struct Aligned {
    app: String,
    letters: Vec<Letter>,
}

/// Whether a character does not count: a space, or what stands for an image.
pub(crate) fn is_blank(c: char) -> bool {
    c.is_whitespace() || c == '\u{fffc}'
}

/// `None` when they are not the same text. The markers of a list (a bullet, a number) may be in the
/// app only: they are not part of what a copy takes.
pub(crate) fn align(read: &str, app: String) -> Option<Aligned> {
    let read: Vec<(u32, char)> = read
        .chars()
        .scan(0u32, |at, c| {
            let start = *at;
            *at += c.len_utf16() as u32;
            Some((start, c))
        })
        .filter(|(_, c)| !is_blank(*c))
        .collect();
    let mut letters = Vec::with_capacity(read.len());
    let mut offset = 0;
    for line in app.split_inclusive(['\n', '\r', '\u{b}', '\u{2028}', '\u{2029}']) {
        let line_letters: Vec<(usize, char)> = line
            .char_indices()
            .map(|(at, c)| (offset + at, c))
            .filter(|(_, c)| !is_blank(*c))
            .collect();
        offset += line.len();
        let rest = read.get(letters.len()..)?;
        let same = |line: &[(usize, char)]| {
            line.len() <= rest.len() && line.iter().zip(rest).all(|(a, r)| a.1 == r.1)
        };
        let line_letters = if same(&line_letters) {
            &line_letters[..]
        } else {
            line_letters
                .get(marker(&line_letters)..)
                .filter(|l| same(l))?
        };
        letters.extend(line_letters.iter().zip(rest).map(|(a, r)| Letter {
            read: r.0,
            app: a.0,
            len: a.1.len_utf8(),
        }));
    }
    (!letters.is_empty() && letters.len() == read.len()).then_some(Aligned { app, letters })
}

/// Where `read` is in the text of a whole page, in UTF-16. `None` unless it is there exactly once:
/// nothing tells which of two was selected.
pub(crate) fn only_place(read: &str, page: &str) -> Option<Range<u32>> {
    let read: String = read.chars().filter(|c| !is_blank(*c)).collect();
    if read.is_empty() {
        return None;
    }
    let mut letters = String::with_capacity(page.len());
    // Where each letter starts in `letters`, and where it is in the page.
    let mut places = Vec::new();
    let mut at = 0u32;
    for c in page.chars() {
        let end = at + c.len_utf16() as u32;
        if !is_blank(c) {
            places.push((letters.len(), at..end));
            letters.push(c);
        }
        at = end;
    }
    let first = letters.find(&read)?;
    if letters.rfind(&read) != Some(first) {
        return None;
    }
    let from = places.partition_point(|(start, _)| *start < first);
    let to = places.partition_point(|(start, _)| *start < first + read.len());
    let found = places.get(from..to)?;
    Some(found.first()?.1.start..found.last()?.1.end)
}

/// How many letters the marker of a list takes at the start of a line.
fn marker(line: &[(usize, char)]) -> usize {
    let digits = line.iter().take_while(|(_, c)| c.is_ascii_digit()).count();
    match line.get(digits) {
        Some((_, '.' | ')')) if (1..=MARKER_DIGITS).contains(&digits) => digits + 1,
        Some((_, '•' | '◦' | '○' | '▪' | '■' | '‣' | '-')) if digits == 0 => 1,
        _ => 0,
    }
}

impl Aligned {
    pub(crate) fn app(&self) -> &str {
        &self.app
    }

    /// Where a UTF-16 range of the text that is read is in the text of the app, in bytes, without
    /// the spaces around it. `None` when it is only spaces.
    pub(crate) fn span(&self, read: Range<u32>) -> Option<Range<usize>> {
        let first = self.letters.partition_point(|l| l.read < read.start);
        let end = self.letters.partition_point(|l| l.read < read.end);
        let letters = self.letters.get(first..end)?;
        let (first, last) = (letters.first()?, letters.last()?);
        Some(first.app..last.app + last.len)
    }
}
