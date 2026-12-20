//! From the display text back to the selection it was rendered from.
//!
//! The highlight times positions in the display text D, the Markdown
//! rendering of the selection (`normalize_text_for_tts`). To draw over the
//! source app, a position in D has to land in the raw selection, the text
//! the app holds. Section 0 of the highlight spec leaves this stage out (the
//! highlight stops at D), so it lives here: an [`OffsetMap`] from D (dst)
//! back to the raw selection (src), found by aligning the words of both,
//! since the renderer records no edits.

use std::ops::Range;

use crate::timeline::align::{common_tokens, push_difference, tokens, Token};
use crate::timeline::{Edit, OffsetMap, Utf16Index};

/// How far ahead in the raw selection a word of D is looked for, in words,
/// when the texts are too long for the exact alignment. Markdown only drops
/// a few words (a link's address, a code block) at a time.
const LOOKAHEAD_TOKENS: usize = 64;

/// The map from `display` back to `raw`: identity when the renderer
/// changed nothing, else the words of both aligned (exactly by the longest
/// common sequence, or greedily within a window for long texts). `None`
/// when no word lines up.
pub fn display_to_raw(raw: &str, display: &str) -> Option<OffsetMap> {
    if raw == display {
        return Some(OffsetMap::identity(raw.len()));
    }
    let src = tokens(raw);
    let dst = tokens(display);
    if src.is_empty() || dst.is_empty() {
        return None;
    }
    let anchors = common_tokens(&src, &dst).unwrap_or_else(|| greedy_anchors(&src, &dst));
    if anchors.is_empty() {
        return None;
    }
    let mut edits = Vec::new();
    let (mut src_at, mut dst_at) = (0usize, 0usize);
    for (i, j) in anchors {
        let (s, d) = (&src[i].range, &dst[j].range);
        push_gap(raw, display, src_at..s.start, dst_at..d.start, &mut edits);
        push_difference(raw, display, s.clone(), d.clone(), &mut edits);
        src_at = s.end;
        dst_at = d.end;
    }
    push_gap(
        raw,
        display,
        src_at..raw.len(),
        dst_at..display.len(),
        &mut edits,
    );
    let map = OffsetMap::from_edits(raw.len(), display.len(), edits).ok()?;
    map.verify(raw, display).then_some(map)
}

/// Each word of `dst` anchored to the next equal word of `src` within
/// [`LOOKAHEAD_TOKENS`], for texts too long for the exact alignment.
fn greedy_anchors(src: &[Token], dst: &[Token]) -> Vec<(usize, usize)> {
    let mut anchors = Vec::new();
    let mut next = 0usize;
    for (j, d) in dst.iter().enumerate() {
        let window = next..(next + LOOKAHEAD_TOKENS).min(src.len());
        if let Some(i) = window.into_iter().find(|&i| src[i].key == d.key) {
            anchors.push((i, j));
            next = i + 1;
        }
    }
    anchors
}

/// The edits for the text between two anchors. When both sides hold the
/// same number of whitespace-separated pieces (`" -- "` rendered as
/// `” – `), each piece is its own edit, so a mark stays with the word it
/// touches. Otherwise the whole gap is one edit.
fn push_gap(src: &str, dst: &str, s: Range<usize>, d: Range<usize>, edits: &mut Vec<Edit>) {
    let pieces = |text: &str, range: Range<usize>| -> Vec<Range<usize>> {
        let mut out = Vec::new();
        let mut start: Option<usize> = None;
        for (i, c) in text[range.clone()].char_indices() {
            match (c.is_whitespace(), start) {
                (false, None) => start = Some(range.start + i),
                (true, Some(st)) => {
                    out.push(st..range.start + i);
                    start = None;
                }
                _ => {}
            }
        }
        if let Some(st) = start {
            out.push(st..range.end);
        }
        out
    };
    let (a, b) = (pieces(src, s.clone()), pieces(dst, d.clone()));
    let spaces_match = |a: &[Range<usize>], b: &[Range<usize>]| {
        // The whitespace around and between the pieces is the same.
        let gaps = |text: &str, outer: &Range<usize>, p: &[Range<usize>]| -> Vec<String> {
            let mut at = outer.start;
            let mut out = Vec::new();
            for r in p {
                out.push(text[at..r.start].to_string());
                at = r.end;
            }
            out.push(text[at..outer.end].to_string());
            out
        };
        gaps(src, &s, a) == gaps(dst, &d, b)
    };
    if !a.is_empty() && a.len() == b.len() && spaces_match(&a, &b) {
        for (x, y) in a.into_iter().zip(b) {
            push_difference(src, dst, x, y, edits);
        }
    } else {
        push_difference(src, dst, s, d, edits);
    }
}

/// The selection as the source app holds it and as the highlight sees it,
/// with the map between them.
#[derive(Debug, Clone)]
pub struct SelectionText {
    raw: String,
    display: String,
    map: OffsetMap,
    raw16: Utf16Index,
    display16: Utf16Index,
}

impl SelectionText {
    /// `None` when `display` cannot be mapped back to `raw`.
    pub fn new(raw: &str, display: &str) -> Option<Self> {
        let map = display_to_raw(raw, display)?;
        Some(Self {
            raw16: Utf16Index::new(raw),
            display16: Utf16Index::new(display),
            raw: raw.to_string(),
            display: display.to_string(),
            map,
        })
    }

    #[cfg(test)]
    pub fn display(&self) -> &str {
        &self.display
    }

    /// The raw selection's UTF-16 range for a UTF-16 range of the display
    /// text, relative to the start of the selection. `None` when the range
    /// is outside the text or lands on raw text with other words than it
    /// shows (a label the renderer added, such as "Quote:").
    pub fn raw_range(&self, display: Range<u32>) -> Option<Range<u32>> {
        if display.start >= display.end || display.end > self.display16.u16_len() {
            return None;
        }
        let d = self.display16.to_byte(display.start)..self.display16.to_byte(display.end);
        let r = self.map.map_back(d.clone());
        if r.start >= r.end || fold(&self.raw[r.clone()]) != fold(&self.display[d]) {
            return None;
        }
        Some(self.raw16.to_u16(r.start)..self.raw16.to_u16(r.end))
    }

    /// The raw text of a raw UTF-16 range, as [`raw_range`](Self::raw_range)
    /// returned it.
    pub fn raw_text(&self, raw: Range<u32>) -> &str {
        &self.raw[self.raw16.to_byte(raw.start)..self.raw16.to_byte(raw.end)]
    }

    /// The words of the display text inside `range` (UTF-16), as UTF-16
    /// ranges: the runs between whitespace.
    pub fn words_in(&self, range: Range<u32>) -> Vec<Range<u32>> {
        let end = range.end.min(self.display16.u16_len());
        if range.start >= end {
            return Vec::new();
        }
        let from = self.display16.to_byte(range.start);
        let text = &self.display[from..self.display16.to_byte(end)];
        let mut out = Vec::new();
        let mut start: Option<usize> = None;
        for (i, c) in text.char_indices() {
            match (c.is_whitespace(), start) {
                (false, None) => start = Some(i),
                (true, Some(s)) => {
                    out.push(self.u16_range(from + s..from + i));
                    start = None;
                }
                _ => {}
            }
        }
        if let Some(s) = start {
            out.push(self.u16_range(from + s..from + text.len()));
        }
        out
    }

    /// The first word of the display text at or after `from` (UTF-16).
    pub fn first_word(&self, from: u32) -> Option<Range<u32>> {
        self.words_in(from..self.display16.u16_len())
            .into_iter()
            .next()
    }

    fn u16_range(&self, bytes: Range<usize>) -> Range<u32> {
        self.display16.to_u16(bytes.start)..self.display16.to_u16(bytes.end)
    }
}

/// The words of a text, without case, accents or punctuation, for
/// comparing a stretch of D with the raw text it maps to.
fn fold(text: &str) -> Vec<String> {
    tokens(text).into_iter().map(|t| t.key).collect()
}

/// Whether the text the app returns for a range is the raw text recorded
/// for it. Line breaks may come back as another separator (`\r`, U+2028),
/// so whitespace compares as whitespace.
pub fn same_text(app: &str, recorded: &str) -> bool {
    let squash = |s: &str| -> Vec<char> {
        let mut out = Vec::new();
        let mut space = false;
        for c in s.chars() {
            if c.is_whitespace() || c == '\u{2028}' || c == '\u{2029}' {
                if !space {
                    out.push(' ');
                }
                space = true;
            } else {
                out.push(c);
                space = false;
            }
        }
        out
    };
    squash(app.trim()) == squash(recorded.trim())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text_normalization::normalize_text_for_tts;

    /// Every word of D maps back to raw text with the same words, and the
    /// map checks out.
    fn assert_maps(raw: &str) -> SelectionText {
        let display = normalize_text_for_tts(raw);
        let text = SelectionText::new(raw, &display)
            .unwrap_or_else(|| panic!("no map for {raw:?} -> {display:?}"));
        assert!(text.map.verify(raw, &display));
        text
    }

    /// The raw text under each word of D that maps.
    fn raw_words(text: &SelectionText) -> Vec<(String, String)> {
        text.words_in(0..text.display16.u16_len())
            .into_iter()
            .filter_map(|w| {
                let shown = text.display
                    [text.display16.to_byte(w.start)..text.display16.to_byte(w.end)]
                    .to_string();
                text.raw_range(w)
                    .map(|r| (shown, text.raw_text(r).to_string()))
            })
            .collect()
    }

    #[test]
    fn the_pt_br_normalizer_cases_map_one_to_one() {
        // WP D's cases. The normalizer runs after D (on each chunk), so D
        // keeps the selection as typed and every word lands on itself.
        for raw in [
            "Em 2026 vamos.",
            "Custa 12,5 km/h.",
            "O Dr. Silva chegou às 14h30.",
            "O IBGE divulgou.",
            "Desde 27/11/2026.",
            "Conheça a fazer.ai hoje.",
        ] {
            let text = assert_maps(raw);
            for (shown, under) in raw_words(&text) {
                assert_eq!(shown, under, "{raw}");
            }
            assert_eq!(
                raw_words(&text).len(),
                raw.split_whitespace().count(),
                "{raw}"
            );
        }
    }

    #[test]
    fn a_block_of_the_normalizer_lands_on_its_raw_words() {
        // "às 14h30" is one block in the timeline: two words of D.
        let raw = "O Dr. Silva chegou às 14h30.";
        let text = assert_maps(raw);
        let at = raw.find("às").unwrap();
        let idx = Utf16Index::new(raw);
        let block = idx.to_u16(at)..idx.to_u16(raw.len() - 1);
        let r = text.raw_range(block).unwrap();
        assert_eq!(text.raw_text(r), "às 14h30");
    }

    #[test]
    fn markdown_marks_are_left_out_of_the_word() {
        let text = assert_maps("Um **negrito** e um _itálico_ aqui.");
        let words = raw_words(&text);
        assert!(words.contains(&("negrito".into(), "negrito".into())));
        assert!(words.contains(&("itálico".into(), "itálico".into())));
    }

    #[test]
    fn smart_punctuation_maps_to_the_typed_marks() {
        let raw = "Ele disse \"olá\" -- e foi... embora.";
        let text = assert_maps(raw);
        let words = raw_words(&text);
        assert!(
            words.contains(&("“olá”".into(), "\"olá\"".into())),
            "{words:?}"
        );
        assert!(words.contains(&("–".into(), "--".into())), "{words:?}");
        assert!(
            words.contains(&("foi…".into(), "foi...".into())),
            "{words:?}"
        );
    }

    #[test]
    fn soft_line_breaks_and_blank_lines_map_across() {
        let raw = "Primeira linha\ncontinua aqui.\n\n\nSegundo parágrafo.";
        let text = assert_maps(raw);
        let words = raw_words(&text);
        assert_eq!(words.len(), raw.split_whitespace().count());
        for (shown, under) in words {
            assert_eq!(shown, under);
        }
    }

    #[test]
    fn a_label_the_renderer_adds_has_no_raw_text() {
        let raw = "> Uma citação curta.";
        let display = normalize_text_for_tts(raw);
        assert!(display.starts_with("Quote:"), "{display}");
        let text = SelectionText::new(raw, &display).unwrap();
        let label = text.first_word(0).unwrap();
        assert_eq!(text.raw_range(label), None);
        let words = raw_words(&text);
        assert!(words.contains(&("citação".into(), "citação".into())));
    }

    #[test]
    fn emoji_and_accents_keep_utf16_offsets() {
        let raw = "Olá 🙂 **mundo** é bom.";
        let text = assert_maps(raw);
        let display = text.display().to_string();
        let d16 = Utf16Index::new(&display);
        let at = display.find("mundo").unwrap();
        let r = text
            .raw_range(d16.to_u16(at)..d16.to_u16(at + "mundo".len()))
            .unwrap();
        let r16 = Utf16Index::new(raw);
        let raw_at = raw.find("mundo").unwrap();
        assert_eq!(r, r16.to_u16(raw_at)..r16.to_u16(raw_at + 5));
    }

    #[test]
    fn a_long_text_aligns_greedily() {
        // Past the exact alignment's size limit (4M token pairs).
        let mut raw = String::new();
        for i in 0..2_500 {
            raw.push_str(&format!("Palavra **{i}** segue\n"));
        }
        let display = normalize_text_for_tts(&raw);
        assert!(common_tokens(&tokens(&raw), &tokens(&display)).is_none());
        let text = SelectionText::new(&raw, &display).expect("greedy map");
        let d16 = Utf16Index::new(&display);
        let at = display.rfind("2499").unwrap();
        let r = text.raw_range(d16.to_u16(at)..d16.to_u16(at + 4)).unwrap();
        assert_eq!(text.raw_text(r), "2499");
    }

    #[test]
    fn texts_with_no_word_in_common_have_no_map() {
        assert!(display_to_raw("abc def", "xyz").is_none());
    }

    #[test]
    fn same_text_ignores_the_line_break_kind() {
        assert!(same_text("um\rdois", "um\ndois"));
        assert!(same_text("um\u{2028}dois", "um dois"));
        assert!(!same_text("um dois", "um tres"));
    }
}
