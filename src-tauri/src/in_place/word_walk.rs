//! Places ranges of a selection in a Chromium page, where a range has no
//! index path: `AXTextMarkerForIndex` anchors on the root of the page and
//! gives the whole page back, and `AXBoundsForRange` on the web area or a
//! text field gives empty rectangles.
//!
//! What works is walking the page's own words with text markers, from the
//! start of the selection: the end of the next word
//! (`AXNextWordEndTextMarkerForTextMarker`), then its start
//! (`AXPreviousWordStartTextMarkerForTextMarker`). Each word the page gives
//! is found in the selected text, in order, which gives the UTF-16 offset
//! of its start and end in the selection. A range then becomes the pair of
//! markers at its two ends: an exact word boundary, or a few characters
//! stepped from the nearest one before it, checked against the selected
//! text.
//!
//! In a contenteditable element the selection's start marker anchors on the
//! container and the word walk does not move from it: the walk then steps
//! through the container's text leaves, one after the other.
//!
//! Platform-neutral, so the walk is tested against a fake page; the macOS
//! side implements [`Markers`] on Accessibility.

use std::ops::Range;

use super::controller::SurfaceError;
use crate::timeline::Utf16Index;

/// The start and end markers of text leaves.
pub type Leaves<M> = Vec<(M, M)>;

/// What the page answers about its text markers.
pub trait Markers {
    type Marker: Clone;

    /// The end of the word after `at` (the end of the word `at` is in,
    /// when it is inside one). `None` at the end of the page.
    fn next_word_end(&self, at: &Self::Marker) -> Result<Option<Self::Marker>, SurfaceError>;
    /// The start of the word that ends at `at`.
    fn previous_word_start(&self, at: &Self::Marker) -> Result<Option<Self::Marker>, SurfaceError>;
    /// One character after `at`.
    fn next(&self, at: &Self::Marker) -> Result<Option<Self::Marker>, SurfaceError>;
    /// The text between two markers.
    fn string(&self, from: &Self::Marker, to: &Self::Marker) -> Result<String, SurfaceError>;
    /// Whether two markers are the same place.
    fn same(&self, a: &Self::Marker, b: &Self::Marker) -> bool;
    /// The start and end markers of every text leaf in the element `at`
    /// anchors on, in reading order.
    fn leaves(&self, at: &Self::Marker) -> Result<Leaves<Self::Marker>, SurfaceError>;
}

/// How many characters that are neither letters nor digits may sit between
/// two words of the page in the selected text (spaces, line breaks, a
/// bullet the page does not count as a word).
const MAX_GAP: usize = 16;

/// Words of the page that are not in the selected text, in a row, before
/// the walk gives up (a list marker, an image's text, the page past the
/// end of the selection).
const MAX_MISSES: usize = 8;

/// Words of the page skipped before the first one is found in the selected
/// text, walking the leaves of a container that holds more than the
/// selection.
const MAX_LEADING_SKIPS: usize = 2000;

/// Single characters stepped to a range end between two word boundaries.
const MAX_STEPS: u32 = 32;

/// Times in a row the word walk may not move before it steps one character
/// on its own.
const MAX_STUCK: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Edge {
    Start,
    End,
}

struct Boundary<M> {
    at: u32,
    edge: Edge,
    marker: M,
}

enum Walk<M> {
    /// The page's words from the selection's start.
    Words {
        cursor: M,
        last_end: Option<M>,
        stuck: usize,
    },
    /// The text leaves of the container, one at a time.
    Leaves {
        leaves: Vec<(M, M)>,
        index: usize,
        /// Where the walk is in the current leaf, and the leaf's text.
        cursor: Option<(M, String, usize)>,
    },
    Done,
}

/// The selected text, aligned with the page's words as far as walked.
pub struct WordWalk<M> {
    raw: String,
    raw16: Utf16Index,
    start: M,
    end: M,
    boundaries: Vec<Boundary<M>>,
    walk: Walk<M>,
    /// Byte and UTF-16 offsets of the selected text aligned so far.
    byte: usize,
    at: u32,
    matched: usize,
    misses: usize,
    skipped: usize,
    tried_leaves: bool,
    /// Queries made, and how many the walk may make: a page that keeps
    /// giving words the selected text does not have stops somewhere.
    steps: usize,
    max_steps: usize,
}

/// Whether `c` belongs to a script written without spaces between words
/// (Chinese, Japanese, Thai, Lao, Khmer, Myanmar), where the page puts word
/// boundaries between two letters.
fn spaceless(c: char) -> bool {
    matches!(c as u32,
        0x0E00..=0x0EFF // Thai, Lao
        | 0x1000..=0x109F // Myanmar
        | 0x1780..=0x17FF // Khmer
        | 0x3040..=0x30FF // Hiragana, Katakana
        | 0x3400..=0x4DBF // CJK extension A
        | 0x4E00..=0x9FFF // CJK unified ideographs
        | 0xF900..=0xFAFF // CJK compatibility ideographs
        | 0xFF66..=0xFF9F // half-width Katakana
        | 0x20000..=0x3FFFF // CJK extensions B and later
    )
}

/// Where `word` starts in `raw`, at byte `from` or after a few characters
/// that are neither letters nor digits. A word ending in a letter or digit
/// must not be followed by one (the page's "a" is not the start of "abc"),
/// unless one of the two is from a script written without spaces.
fn find_word(raw: &str, from: usize, word: &str) -> Option<usize> {
    let last = word.chars().last().filter(|c| c.is_alphanumeric());
    let mut at = from;
    for _ in 0..=MAX_GAP {
        let rest = raw.get(at..)?;
        if let Some(tail) = rest.strip_prefix(word) {
            let joined = match (last, tail.chars().next()) {
                (Some(l), Some(a)) => a.is_alphanumeric() && !spaceless(l) && !spaceless(a),
                _ => false,
            };
            if !joined {
                return Some(at);
            }
        }
        let c = rest.chars().next()?;
        if c.is_alphanumeric() {
            return None;
        }
        at += c.len_utf8();
    }
    None
}

/// Whether the page gave half a character for a word: Chromium splits a
/// character outside the Basic Multilingual Plane (an emoji) into its two
/// UTF-16 halves, and half of one reads as U+FFFD.
fn is_half_character(word: &str) -> bool {
    !word.is_empty() && word.chars().all(|c| c == char::REPLACEMENT_CHARACTER)
}

impl<M: Clone> WordWalk<M> {
    /// The walk over `raw`, selected from `start` to `end` in the page.
    pub fn new(raw: &str, start: M, end: M) -> Self {
        Self {
            raw: raw.to_string(),
            raw16: Utf16Index::new(raw),
            boundaries: vec![Boundary {
                at: 0,
                edge: Edge::Start,
                marker: start.clone(),
            }],
            walk: Walk::Words {
                cursor: start.clone(),
                last_end: None,
                stuck: 0,
            },
            start,
            end,
            byte: 0,
            at: 0,
            matched: 0,
            misses: 0,
            skipped: 0,
            tried_leaves: false,
            steps: 0,
            max_steps: raw.len() * 4 + MAX_LEADING_SKIPS + 100,
        }
    }

    fn len16(&self) -> u32 {
        self.raw16.u16_len()
    }

    /// The selected text at a UTF-16 range.
    fn raw_text(&self, range: Range<u32>) -> &str {
        &self.raw[self.raw16.to_byte(range.start)..self.raw16.to_byte(range.end)]
    }

    /// The markers at the two ends of `range` (UTF-16, relative to the
    /// selection). `Ok(None)` when the page's words do not reach it.
    pub fn markers<P: Markers<Marker = M>>(
        &mut self,
        page: &P,
        range: Range<u32>,
    ) -> Result<Option<(M, M)>, SurfaceError> {
        if range.start >= range.end || range.end > self.len16() {
            return Ok(None);
        }
        let Some(from) = self.marker_at(page, range.start, Edge::Start)? else {
            return Ok(None);
        };
        let Some(to) = self.marker_at(page, range.end, Edge::End)? else {
            return Ok(None);
        };
        Ok(Some((from, to)))
    }

    fn marker_at<P: Markers<Marker = M>>(
        &mut self,
        page: &P,
        at: u32,
        edge: Edge,
    ) -> Result<Option<M>, SurfaceError> {
        while self.at <= at && !matches!(self.walk, Walk::Done) {
            self.step(page)?;
        }
        let exact = |e: Option<Edge>| {
            self.boundaries
                .iter()
                .rev()
                .find(|b| b.at == at && e.is_none_or(|e| b.edge == e))
                .map(|b| b.marker.clone())
        };
        if let Some(m) = exact(Some(edge)).or_else(|| exact(None)) {
            return Ok(Some(m));
        }
        if at == self.len16() {
            return Ok(Some(self.end.clone()));
        }
        // Between two boundaries: step from the nearest one before.
        let Some(base) = self.boundaries.iter().rev().find(|b| b.at < at) else {
            return Ok(None);
        };
        if at - base.at > MAX_STEPS {
            return Ok(None);
        }
        let (base_at, mut marker) = (base.at, base.marker.clone());
        for _ in base_at..at {
            match page.next(&marker)? {
                Some(next) => marker = next,
                None => return Ok(None),
            }
        }
        let base_marker = &self
            .boundaries
            .iter()
            .rev()
            .find(|b| b.at == base_at)
            .expect("the base boundary")
            .marker;
        let stepped = page.string(base_marker, &marker)?;
        Ok((stepped == self.raw_text(base_at..at)).then_some(marker))
    }

    /// One word further. A failed query leaves the walk where it was, to be
    /// tried again.
    fn step<P: Markers<Marker = M>>(&mut self, page: &P) -> Result<(), SurfaceError> {
        self.steps += 1;
        if self.steps > self.max_steps {
            self.walk = Walk::Done;
            return Ok(());
        }
        match &self.walk {
            Walk::Done => Ok(()),
            Walk::Words { .. } => self.step_word(page),
            Walk::Leaves { .. } => self.step_leaf(page),
        }
    }

    fn step_word<P: Markers<Marker = M>>(&mut self, page: &P) -> Result<(), SurfaceError> {
        let Walk::Words {
            cursor,
            last_end,
            stuck,
        } = &self.walk
        else {
            return Ok(());
        };
        let (cursor, last_end, stuck) = (cursor.clone(), last_end.clone(), *stuck);
        let Some(end) = page.next_word_end(&cursor)? else {
            return self.words_ran_out(page);
        };
        if last_end.as_ref().is_some_and(|l| page.same(l, &end)) {
            // The walk did not move: one character on, or the leaves.
            let stuck = stuck + 1;
            if stuck > MAX_STUCK || (self.matched == 0 && stuck >= 3) {
                return self.words_ran_out(page);
            }
            let cursor = page.next(&cursor)?.unwrap_or(cursor);
            self.walk = Walk::Words {
                cursor,
                last_end,
                stuck,
            };
            return Ok(());
        }
        let start = page.previous_word_start(&end)?.unwrap_or(cursor);
        let word = page.string(&start, &end)?;
        self.walk = Walk::Words {
            cursor: end.clone(),
            last_end: Some(end.clone()),
            stuck: 0,
        };
        self.accept(&word, start, end);
        if self.matched == 0 && self.misses >= 3 {
            return self.words_ran_out(page);
        }
        Ok(())
    }

    fn step_leaf<P: Markers<Marker = M>>(&mut self, page: &P) -> Result<(), SurfaceError> {
        let Walk::Leaves {
            leaves,
            index,
            cursor,
        } = &self.walk
        else {
            return Ok(());
        };
        let Some((leaf_start, leaf_end)) = leaves.get(*index).cloned() else {
            self.walk = Walk::Done;
            return Ok(());
        };
        let (at, text, pos) = match cursor.clone() {
            Some(c) => c,
            None => {
                let text = page.string(&leaf_start, &leaf_end)?;
                (leaf_start, text, 0)
            }
        };
        let mut half = None;
        let found = match page.next_word_end(&at)? {
            None => None,
            Some(end) => {
                let start = page
                    .previous_word_start(&end)?
                    .unwrap_or_else(|| at.clone());
                let word = page.string(&start, &end)?;
                if is_half_character(&word) {
                    half = Some(end.clone());
                }
                // A word past the leaf's own text is the next leaf's.
                (!word.is_empty())
                    .then(|| find_word(&text, pos, &word))
                    .flatten()
                    .map(|found| (start, end, word, found))
            }
        };
        let Walk::Leaves { index, cursor, .. } = &mut self.walk else {
            return Ok(());
        };
        match found {
            // Half an emoji is still this leaf's: the walk goes past it and
            // the leaf's text is matched from where it was.
            None if half.is_some() => {
                *cursor = half.map(|end| (end, text, pos));
            }
            None => {
                *index += 1;
                *cursor = None;
            }
            Some((start, end, word, found)) => {
                let pos = found + word.len();
                if pos >= text.len() {
                    *index += 1;
                    *cursor = None;
                } else {
                    *cursor = Some((end.clone(), text, pos));
                }
                self.accept(&word, start, end);
            }
        }
        Ok(())
    }

    /// The word walk gave nothing: walk the container's leaves, once.
    fn words_ran_out<P: Markers<Marker = M>>(&mut self, page: &P) -> Result<(), SurfaceError> {
        if self.matched > 0 || self.tried_leaves {
            self.walk = Walk::Done;
            return Ok(());
        }
        let leaves = page.leaves(&self.start)?;
        self.tried_leaves = true;
        self.misses = 0;
        self.walk = if leaves.is_empty() {
            Walk::Done
        } else {
            Walk::Leaves {
                leaves,
                index: 0,
                cursor: None,
            }
        };
        Ok(())
    }

    /// Finds a word of the page in the selected text, after what is
    /// already aligned, and records its two ends.
    fn accept(&mut self, word: &str, start: M, end: M) {
        if word.is_empty() || word.trim() != word {
            return;
        }
        match find_word(&self.raw, self.byte, word) {
            Some(at) => {
                let from = self.raw16.to_u16(at);
                let to = self.raw16.to_u16(at + word.len());
                self.boundaries.push(Boundary {
                    at: from,
                    edge: Edge::Start,
                    marker: start,
                });
                self.boundaries.push(Boundary {
                    at: to,
                    edge: Edge::End,
                    marker: end,
                });
                self.byte = at + word.len();
                self.at = to;
                self.matched += 1;
                self.misses = 0;
                if self.byte >= self.raw.len() {
                    self.walk = Walk::Done;
                }
            }
            None if self.matched == 0 && matches!(self.walk, Walk::Leaves { .. }) => {
                // Leaves before the selection, in a container that holds
                // more than it.
                self.skipped += 1;
                if self.skipped > MAX_LEADING_SKIPS {
                    self.walk = Walk::Done;
                }
            }
            None => {
                self.misses += 1;
                if self.misses > MAX_MISSES {
                    self.walk = Walk::Done;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A page as Chromium splits it: a word is a run of letters and digits
    /// or one other visible character. A marker is a UTF-16 offset in the
    /// page's text.
    struct Page {
        text: Vec<u16>,
        /// Leaves for the contenteditable walk: UTF-16 ranges.
        leaves: Vec<Range<u32>>,
        /// The next query fails, once.
        fail_once: Cell<bool>,
        /// Gives each half of a surrogate pair as a word of its own, as
        /// Chromium does with an emoji.
        split_pairs: bool,
    }

    impl Page {
        fn new(text: &str) -> Self {
            Self {
                text: text.encode_utf16().collect(),
                leaves: Vec::new(),
                fail_once: Cell::new(false),
                split_pairs: false,
            }
        }

        fn at(&self, i: u32) -> Option<char> {
            char::decode_utf16(self.text.get(i as usize..)?.iter().copied())
                .next()
                .and_then(Result::ok)
        }

        fn is_word(c: char) -> bool {
            c.is_alphanumeric()
        }

        fn fail(&self) -> Result<(), SurfaceError> {
            if self.fail_once.replace(false) {
                Err(SurfaceError::Failed)
            } else {
                Ok(())
            }
        }
    }

    /// A marker anchored on a contenteditable container: the word walk
    /// does not move from it, and it holds no text.
    const CONTAINER: u32 = u32::MAX;

    impl Markers for Page {
        type Marker = u32;

        fn next_word_end(&self, at: &u32) -> Result<Option<u32>, SurfaceError> {
            self.fail()?;
            if *at == CONTAINER {
                return Ok(Some(CONTAINER));
            }
            let mut i = *at;
            while self.at(i).is_some_and(char::is_whitespace) {
                i += 1;
            }
            if self.split_pairs
                && self
                    .text
                    .get(i as usize)
                    .is_some_and(|u| (0xD800..0xE000).contains(u))
            {
                return Ok(Some(i + 1));
            }
            let Some(c) = self.at(i) else {
                return Ok(None);
            };
            if !Self::is_word(c) || spaceless(c) {
                return Ok(Some(i + c.len_utf16() as u32));
            }
            while let Some(c) = self.at(i).filter(|c| Self::is_word(*c) && !spaceless(*c)) {
                i += c.len_utf16() as u32;
            }
            Ok(Some(i))
        }

        fn previous_word_start(&self, at: &u32) -> Result<Option<u32>, SurfaceError> {
            if *at == CONTAINER {
                return Ok(Some(CONTAINER));
            }
            let mut i = *at;
            let prev = |i: u32| {
                (i > 0).then(|| {
                    let back = if (0xDC00..0xE000).contains(&self.text[i as usize - 1]) {
                        2
                    } else {
                        1
                    };
                    (i - back, self.at(i - back).unwrap())
                })
            };
            let Some((j, c)) = prev(i) else {
                return Ok(None);
            };
            if !Self::is_word(c) || spaceless(c) {
                return Ok(Some(j));
            }
            while let Some((j, _)) = prev(i).filter(|(_, c)| Self::is_word(*c) && !spaceless(*c)) {
                i = j;
            }
            Ok(Some(i))
        }

        fn next(&self, at: &u32) -> Result<Option<u32>, SurfaceError> {
            if *at == CONTAINER {
                return Ok(Some(CONTAINER));
            }
            Ok(((*at as usize) < self.text.len()).then_some(at + 1))
        }

        fn string(&self, from: &u32, to: &u32) -> Result<String, SurfaceError> {
            if *from == CONTAINER || *to == CONTAINER {
                return Ok(String::new());
            }
            Ok(String::from_utf16_lossy(
                &self.text[*from as usize..*to as usize],
            ))
        }

        fn same(&self, a: &u32, b: &u32) -> bool {
            a == b
        }

        fn leaves(&self, _at: &u32) -> Result<Leaves<u32>, SurfaceError> {
            Ok(self.leaves.iter().map(|r| (r.start, r.end)).collect())
        }
    }

    /// The UTF-16 range of `needle` in `text`, from byte `from`.
    fn range16(text: &str, needle: &str, from: usize) -> Range<u32> {
        let at = from + text[from..].find(needle).unwrap();
        let start = text[..at].encode_utf16().count() as u32;
        start..start + needle.encode_utf16().count() as u32
    }

    /// The page's text at the markers placed for `needle`, a range of the
    /// selected text.
    fn placed(walk: &mut WordWalk<u32>, page: &Page, raw: &str, needle: &str) -> Option<String> {
        let (a, b) = walk.markers(page, range16(raw, needle, 0)).unwrap()?;
        Some(page.string(&a, &b).unwrap())
    }

    #[test]
    fn every_word_of_a_selection_lands_on_its_own_text() {
        let page_text =
            "Título. O leitor da fazer.ai destaca a palavra, sem abrir outra janela. Fim";
        let page = Page::new(page_text);
        let sel = range16(page_text, "O leitor", 0).start..range16(page_text, "janela.", 0).end;
        let raw = String::from_utf16(&page.text[sel.start as usize..sel.end as usize]).unwrap();
        let mut walk = WordWalk::new(&raw, sel.start, sel.end);
        for word in [
            "O",
            "leitor",
            "fazer.ai",
            "palavra,",
            "palavra",
            "janela.",
            "outra janela",
        ] {
            assert_eq!(placed(&mut walk, &page, &raw, word).as_deref(), Some(word));
        }
    }

    #[test]
    fn a_range_inside_a_word_is_stepped_to_and_checked() {
        let page = Page::new("bem-vindo ao meio");
        let raw = "bem-vindo ao meio";
        let mut walk = WordWalk::new(raw, 0, 17);
        assert_eq!(placed(&mut walk, &page, raw, "ndo").as_deref(), Some("ndo"));
        assert_eq!(
            placed(&mut walk, &page, raw, "bem-vindo").as_deref(),
            Some("bem-vindo")
        );
    }

    #[test]
    fn line_breaks_and_a_bullet_between_words_are_skipped() {
        // The selected text has a paragraph break where the page has one
        // line break, and a bullet the page does not give as a word.
        let page = Page::new("Primeiro parágrafo.\n• Segundo item");
        let raw = "Primeiro parágrafo.\n\n• Segundo item";
        let mut walk = WordWalk::new(raw, 0, page.text.len() as u32);
        assert_eq!(
            placed(&mut walk, &page, raw, "Segundo").as_deref(),
            Some("Segundo")
        );
        assert_eq!(
            placed(&mut walk, &page, raw, "item").as_deref(),
            Some("item")
        );
    }

    #[test]
    fn a_word_outside_the_selected_text_is_never_placed() {
        let page = Page::new("um dois três");
        let raw = "um dois três";
        let mut walk = WordWalk::new(raw, 0, page.text.len() as u32);
        // Past the end of the selected text.
        assert_eq!(walk.markers(&page, 10..14).unwrap(), None);
        // An empty range.
        assert_eq!(walk.markers(&page, 3..3).unwrap(), None);
    }

    #[test]
    fn a_page_word_that_the_selection_lacks_does_not_shift_the_rest() {
        // The page reads an image's label where the selected text has none.
        let page = Page::new("antes Figura depois do fim");
        let raw = "antes depois do fim";
        let mut walk = WordWalk::new(raw, 0, page.text.len() as u32);
        assert_eq!(
            placed(&mut walk, &page, raw, "depois").as_deref(),
            Some("depois")
        );
        assert_eq!(placed(&mut walk, &page, raw, "fim").as_deref(), Some("fim"));
    }

    #[test]
    fn a_failed_query_is_retried_from_where_the_walk_stopped() {
        let page = Page::new("um dois três quatro");
        let raw = "um dois três quatro";
        let mut walk = WordWalk::new(raw, 0, page.text.len() as u32);
        page.fail_once.set(true);
        assert_eq!(
            walk.markers(&page, range16(raw, "três", 0)),
            Err(SurfaceError::Failed)
        );
        assert_eq!(
            placed(&mut walk, &page, raw, "três").as_deref(),
            Some("três")
        );
    }

    #[test]
    fn a_container_anchored_start_walks_the_leaves() {
        // A contenteditable: the selection's start marker anchors on the
        // container, the words are reached through its text leaves, and the
        // leaf before the selection is skipped.
        let text = "Antes da seleção. O leitor destaca a palavra.";
        let mut page = Page::new(text);
        let before = range16(text, "Antes da seleção.", 0);
        let selected = range16(text, "O leitor destaca a palavra.", 0);
        page.leaves = vec![before, selected.clone()];
        let raw = "O leitor destaca a palavra.";
        let mut walk = WordWalk::new(raw, CONTAINER, selected.end);
        for word in ["O", "destaca", "a palavra"] {
            assert_eq!(placed(&mut walk, &page, raw, word).as_deref(), Some(word));
        }
    }

    #[test]
    fn half_an_emoji_does_not_end_the_leaf() {
        // Chromium gives each half of the emoji as a word, which reads as
        // U+FFFD: the words after it in the same leaf are still placed.
        // The words far past the emoji are out of reach of stepping one
        // character at a time from the last word placed.
        let raw = "Um emoji 🙂 no meio de uma frase comprida que vai bem longe até o fim.";
        let text = format!("Antes. {raw}");
        let mut page = Page::new(&text);
        page.split_pairs = true;
        let before = range16(&text, "Antes.", 0);
        let selected = range16(&text, raw, 0);
        page.leaves = vec![before, selected.clone()];
        let mut walk = WordWalk::new(raw, CONTAINER, selected.end);
        for word in ["emoji", "no", "comprida", "fim"] {
            assert_eq!(placed(&mut walk, &page, raw, word).as_deref(), Some(word));
        }
    }

    #[test]
    fn half_an_emoji_in_the_page_words_is_skipped() {
        let raw = "Um emoji 🙂 no meio de uma frase comprida que vai bem longe até o fim.";
        let mut page = Page::new(raw);
        page.split_pairs = true;
        let mut walk = WordWalk::new(raw, 0, page.text.len() as u32);
        for word in ["emoji", "no", "comprida", "fim"] {
            assert_eq!(placed(&mut walk, &page, raw, word).as_deref(), Some(word));
        }
    }

    #[test]
    fn half_a_character_is_told_from_a_word() {
        assert!(is_half_character("\u{FFFD}"));
        assert!(!is_half_character(""));
        assert!(!is_half_character("a\u{FFFD}"));
    }

    #[test]
    fn find_word_skips_only_what_is_not_a_letter_or_digit() {
        assert_eq!(find_word("§1. Este", 0, "1"), Some(2));
        assert_eq!(find_word("  \n\nEste", 0, "Este"), Some(4));
        assert_eq!(find_word("abc Este", 0, "Este"), None);
        assert_eq!(find_word("abc", 0, "a"), None);
        assert_eq!(find_word("fazer.ai", 0, "fazer"), Some(0));
        // Words of a script written without spaces meet with no gap.
        assert_eq!(find_word("読み上げ", 0, "読み"), Some(0));
        assert_eq!(find_word("中文abc", 0, "中文"), Some(0));
        assert_eq!(find_word("ab中文", 0, "ab"), Some(0));
    }
}
