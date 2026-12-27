//! Timed stretches of the display text.

use std::ops::Range;

/// A timed stretch of the display slice, before it becomes a timed span.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Block {
    pub(super) display: Range<usize>,
    pub(super) start: u64,
    pub(super) end: Option<u64>,
}

/// Merges the words that land on the same stretch of the display into one
/// block, from the first one's start to the last one's end, and keeps the
/// blocks in order without overlap. A word with no display text of its
/// own (an insertion) joins the block before it, or the one after.
pub(super) fn merge_blocks(words: Vec<Block>) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    let mut pending: Option<u64> = None;
    for mut w in words {
        if let Some(last) = out.last_mut() {
            if w.display.is_empty() || w.display.start < last.display.end {
                last.display =
                    last.display.start.min(w.display.start)..last.display.end.max(w.display.end);
                last.end = match (last.end, w.end) {
                    (Some(a), Some(b)) => Some(a.max(b)),
                    _ => None,
                };
                continue;
            }
            let floor = last.end.unwrap_or(last.start);
            if last.end.is_none() {
                last.end = Some(w.start.max(last.start));
            }
            w.start = w.start.max(floor);
            w.end = w.end.map(|e| e.max(w.start));
        } else if w.display.is_empty() {
            pending = Some(pending.map_or(w.start, |p| p.min(w.start)));
            continue;
        }
        if let Some(p) = pending.take() {
            w.start = w.start.min(p);
        }
        out.push(w);
    }
    out
}

pub(super) fn rescale(t: u64, from: u32, to: u32) -> u64 {
    if from == to || from == 0 || to == 0 {
        t
    } else {
        ((t as u128 * to as u128 + from as u128 / 2) / from as u128) as u64
    }
}

/// `range` inside `text`, on character boundaries.
pub(super) fn clamp_range(range: &Range<usize>, text: &str) -> Range<usize> {
    let mut start = range.start.min(text.len());
    let mut end = range.end.min(text.len()).max(start);
    while !text.is_char_boundary(start) {
        start -= 1;
    }
    while !text.is_char_boundary(end) {
        end += 1;
    }
    start..end
}
