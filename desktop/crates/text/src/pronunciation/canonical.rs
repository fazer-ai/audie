//! The form texts and terms are compared in.

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;
use unicode_segmentation::UnicodeSegmentation;

/// A piece of text in matching order: one grapheme, or a whole run of
/// whitespace, with its byte span in the original string.
pub(super) struct Segment {
    pub(super) start: usize,
    pub(super) end: usize,
    /// Canonical form: NFC with punctuation folded, or " " for whitespace.
    canonical: String,
    pub(super) is_word: bool,
}

pub(super) fn segment(text: &str) -> Vec<Segment> {
    let mut segments: Vec<Segment> = Vec::new();
    for (start, grapheme) in text.grapheme_indices(true) {
        let end = start + grapheme.len();
        if grapheme.chars().all(char::is_whitespace) {
            if let Some(last) = segments.last_mut().filter(|s| s.canonical == " ") {
                last.end = end;
                continue;
            }
            segments.push(Segment {
                start,
                end,
                canonical: " ".to_string(),
                is_word: false,
            });
            continue;
        }
        segments.push(Segment {
            start,
            end,
            canonical: canonical_grapheme(grapheme),
            is_word: grapheme_is_word(grapheme),
        });
    }
    segments
}

fn canonical_grapheme(grapheme: &str) -> String {
    let mut out = String::with_capacity(grapheme.len());
    for c in grapheme.nfc() {
        match c {
            '\u{2018}' | '\u{2019}' | '\u{201B}' | '\u{02BC}' | '\u{2032}' => out.push('\''),
            '\u{201C}' | '\u{201D}' | '\u{201E}' | '\u{201F}' | '\u{2033}' => out.push('"'),
            '\u{2026}' => out.push_str("..."),
            other => out.push(other),
        }
    }
    out
}

fn fold_case(canonical: &str) -> impl Iterator<Item = char> + '_ {
    canonical
        .chars()
        .flat_map(char::to_lowercase)
        .map(|c| if c == '\u{03C2}' { '\u{03C3}' } else { c })
}

/// Whether a grapheme counts as a word character: a leading Prepend
/// character that is a letter (U+0D4E) makes it one, whatever follows in
/// the grapheme; otherwise its base character (the first past the Prepend
/// ones: U+0600 before a digit is a digit) decides, so a symbol followed by
/// a variation selector (a mark) is still a symbol. A mark that starts its
/// own grapheme (nothing to attach to) counts as a word character.
fn grapheme_is_word(grapheme: &str) -> bool {
    let mut chars = grapheme.chars().peekable();
    while let Some(c) = chars.next_if(|c| is_prepend(*c)) {
        if is_word_char(c) {
            return true;
        }
    }
    chars.next().is_some_and(is_word_char)
}

/// Grapheme_Cluster_Break=Prepend (Unicode 16): characters that join the
/// grapheme of what follows them.
fn is_prepend(c: char) -> bool {
    matches!(
        c,
        '\u{0600}'..='\u{0605}'
            | '\u{06DD}'
            | '\u{070F}'
            | '\u{0890}'..='\u{0891}'
            | '\u{08E2}'
            | '\u{0D4E}'
            | '\u{110BD}'
            | '\u{110CD}'
            | '\u{111C2}'..='\u{111C3}'
            | '\u{113D1}'
            | '\u{1193F}'
            | '\u{11941}'
            | '\u{11A3A}'
            | '\u{11A84}'..='\u{11A89}'
            | '\u{11D46}'
            | '\u{11F02}'
    )
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || is_combining_mark(c)
}

/// A term in the same canonical units as `View`.
pub(super) struct TermKey {
    pub(super) units: Vec<char>,
    pub(super) starts_word: bool,
    pub(super) ends_word: bool,
}

impl TermKey {
    pub(super) fn new(term: &str, case_sensitive: bool) -> Self {
        let segments = segment(term.trim());
        let mut units = Vec::new();
        for s in &segments {
            if case_sensitive {
                units.extend(s.canonical.chars());
            } else {
                units.extend(fold_case(&s.canonical));
            }
        }
        Self {
            units,
            starts_word: segments.first().is_some_and(|s| s.is_word),
            ends_word: segments.last().is_some_and(|s| s.is_word),
        }
    }
}

/// The text as one sequence of canonical units, with the unit offset where
/// each segment starts.
pub(super) struct View {
    pub(super) units: Vec<char>,
    /// `first_unit[i]` is where segment `i` starts. Has one extra entry for
    /// the end of the text.
    pub(super) first_unit: Vec<usize>,
    /// Segment that starts at a given unit offset, if any.
    segment_at_unit: Vec<Option<usize>>,
}

impl View {
    pub(super) fn new(segments: &[Segment], fold: bool) -> Self {
        let mut units = Vec::new();
        let mut first_unit = Vec::with_capacity(segments.len() + 1);
        for s in segments {
            first_unit.push(units.len());
            if fold {
                units.extend(fold_case(&s.canonical));
            } else {
                units.extend(s.canonical.chars());
            }
        }
        first_unit.push(units.len());
        let mut segment_at_unit = vec![None; units.len() + 1];
        for (index, unit) in first_unit.iter().enumerate() {
            segment_at_unit[*unit] = Some(index);
        }
        Self {
            units,
            first_unit,
            segment_at_unit,
        }
    }

    /// The exclusive end segment of `len` units starting at segment
    /// `start`, if they end on a segment boundary.
    pub(super) fn end_segment(&self, start: usize, len: usize) -> Option<usize> {
        let to = self.first_unit[start] + len;
        self.segment_at_unit.get(to).copied().flatten()
    }
}
