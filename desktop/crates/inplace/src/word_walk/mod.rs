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
//! The walk is tested against a fake page. The macOS backend implements
//! [`Markers`] on Accessibility.

mod find;
#[cfg(test)]
mod tests;

use std::ops::Range;

use audie_timeline::Utf16Index;

use crate::surface::SurfaceError;
use find::{find_word, is_half_character};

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
        let (base_at, base) = (base.at, base.marker.clone());
        let mut marker = base.clone();
        for _ in base_at..at {
            match page.next(&marker)? {
                Some(next) => marker = next,
                None => return Ok(None),
            }
        }
        let stepped = page.string(&base, &marker)?;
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
