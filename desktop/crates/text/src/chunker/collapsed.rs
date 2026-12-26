//! The whitespace-collapsed text and its places in the display text.

use std::ops::Range;

use audie_timeline::{ChunkText, Edit, OffsetMap};

/// The text the chunker cuts (whitespace runs collapsed to one space,
/// trimmed), with the way back to the display text.
pub(super) struct Collapsed {
    text: String,
    /// For each byte of `text`, the bytes of the display text it stands
    /// for: one byte of the same character, or the whole whitespace run a
    /// space replaced.
    to_display: Vec<Range<usize>>,
    /// For each byte of the display text that is not whitespace, its byte
    /// in `text`.
    from_display: Vec<usize>,
}

impl Collapsed {
    pub(super) fn new(display: &str) -> Self {
        let mut text = String::with_capacity(display.len());
        let mut to_display = Vec::with_capacity(display.len());
        let mut from_display = vec![0usize; display.len() + 1];
        let mut run: Option<usize> = None;
        for (idx, ch) in display.char_indices() {
            if ch.is_whitespace() {
                run.get_or_insert(idx);
                continue;
            }
            if let Some(run_start) = run.take()
                && !text.is_empty()
            {
                text.push(' ');
                to_display.push(run_start..idx);
            }
            for k in 0..ch.len_utf8() {
                from_display[idx + k] = text.len() + k;
                to_display.push(idx + k..idx + k + 1);
            }
            text.push(ch);
        }
        Self {
            text,
            to_display,
            from_display,
        }
    }

    pub(super) fn text(&self) -> &str {
        &self.text
    }

    /// A trimmed, non-empty range of the display text in the collapsed text.
    pub(super) fn collapsed_range(&self, range: Range<usize>) -> Range<usize> {
        let start = self.from_display[range.start];
        let end = self.from_display[range.end - 1] + 1;
        start..end
    }

    /// A non-empty range of the collapsed text in the display text.
    pub(super) fn display_range(&self, range: Range<usize>) -> Range<usize> {
        self.to_display[range.start].start..self.to_display[range.end - 1].end
    }

    /// The chunk of `range`, with its place in `display`.
    pub(super) fn chunk(&self, display: &str, range: Range<usize>) -> ChunkText {
        let text = self.text[range.clone()].to_string();
        let shown = self.display_range(range.clone());
        // Each collapsed space whose run was not a single space is an edit
        // from the run (in the display slice) to the space (in the chunk).
        let edits: Vec<Edit> = range
            .clone()
            .filter(|&i| self.text.as_bytes()[i] == b' ')
            .filter(|&i| &display[self.to_display[i].clone()] != " ")
            .map(|i| Edit {
                src: self.to_display[i].start - shown.start..self.to_display[i].end - shown.start,
                dst: i - range.start..i - range.start + 1,
            })
            .collect();
        let to_display =
            OffsetMap::from_edits(shown.len(), text.len(), edits).unwrap_or_else(|e| {
                tracing::error!(error = %e, "chunk map refused");
                OffsetMap::whole(shown.len(), text.len())
            });
        ChunkText {
            text,
            display: shown,
            to_display,
        }
    }
}
