//! Maps a derived text (dst) back to the text it came from (src).
//!
//! A map is a list of [`Edit`]s: each says that the bytes `src` became the
//! bytes `dst`. Outside the edits both texts are identical byte for byte, so
//! every position there maps by a fixed offset. A range that touches an edit
//! maps to the whole edit, which is how "2026" spoken as four words comes
//! back as one block.

mod compose;
#[cfg(test)]
mod tests;

use std::ops::Range;

/// One edit: `src` became `dst`. Either side may be empty (an insertion or
/// a deletion), not both.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub src: Range<usize>,
    pub dst: Range<usize>,
}

/// Why a list of edits or a composition was refused. Every `index` is the
/// position in the list given to [`OffsetMap::from_edits`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MapError {
    #[error("edit {index} has a range that ends before it starts")]
    Inverted { index: usize },
    #[error("edit {index} reaches past the end of its text")]
    OutOfBounds { index: usize },
    /// In src or in dst.
    #[error("edit {index} starts before the previous one ends")]
    Overlap { index: usize },
    /// The unchanged text before this edit (or after the last one, with `index`
    /// equal to the number of edits) has different lengths in src and dst.
    #[error("the unchanged text before edit {index} differs in length")]
    LengthMismatch { index: usize },
    /// The first map ends in a text of another length than the one the second
    /// map starts from ([`OffsetMap::try_then`]).
    #[error("the maps meet in different texts: {first} and {second} bytes")]
    MiddleMismatch { first: usize, second: usize },
}

/// Map of a derived text (dst) back to its source (src). Edits are ordered
/// and do not overlap, in src and in dst.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OffsetMap {
    src_len: usize,
    dst_len: usize,
    edits: Vec<Edit>,
}

/// Which end of a range a position is: a start takes an edit that begins at
/// it, an end takes an edit that finishes at it.
#[derive(Clone, Copy)]
enum Side {
    Start,
    End,
}

impl OffsetMap {
    /// A text that did not change.
    pub fn identity(len: usize) -> Self {
        Self {
            src_len: len,
            dst_len: len,
            edits: Vec::new(),
        }
    }

    /// The whole text is one edit: every range maps back to all of src.
    pub fn whole(src_len: usize, dst_len: usize) -> Self {
        let edits = if src_len == 0 && dst_len == 0 {
            Vec::new()
        } else {
            vec![Edit {
                src: 0..src_len,
                dst: 0..dst_len,
            }]
        };
        Self {
            src_len,
            dst_len,
            edits,
        }
    }

    /// Builds a map from edits ordered by position. Edits empty on both sides
    /// are dropped. Checks the order, the overlaps and that the text between
    /// edits has the same length on both sides.
    pub fn from_edits(src_len: usize, dst_len: usize, edits: Vec<Edit>) -> Result<Self, MapError> {
        let given = edits.len();
        let mut kept = Vec::with_capacity(given);
        let (mut src_at, mut dst_at) = (0usize, 0usize);
        for (index, e) in edits.into_iter().enumerate() {
            if e.src.start == e.src.end && e.dst.start == e.dst.end {
                continue;
            }
            if e.src.start > e.src.end || e.dst.start > e.dst.end {
                return Err(MapError::Inverted { index });
            }
            if e.src.end > src_len || e.dst.end > dst_len {
                return Err(MapError::OutOfBounds { index });
            }
            if e.src.start < src_at || e.dst.start < dst_at {
                return Err(MapError::Overlap { index });
            }
            if e.src.start - src_at != e.dst.start - dst_at {
                return Err(MapError::LengthMismatch { index });
            }
            src_at = e.src.end;
            dst_at = e.dst.end;
            kept.push(e);
        }
        if src_len - src_at != dst_len - dst_at {
            return Err(MapError::LengthMismatch { index: given });
        }
        Ok(Self {
            src_len,
            dst_len,
            edits: kept,
        })
    }

    /// Length of the source, in bytes.
    pub fn src_len(&self) -> usize {
        self.src_len
    }

    /// Length of the derived text, in bytes.
    pub fn dst_len(&self) -> usize {
        self.dst_len
    }

    /// The edits in order, none empty on both sides.
    pub fn edits(&self) -> &[Edit] {
        &self.edits
    }

    /// Whether the text did not change.
    pub fn is_identity(&self) -> bool {
        self.edits.is_empty()
    }

    /// Whether this map describes `src` becoming `dst`: the lengths match,
    /// every edit boundary is a character boundary and the text outside the
    /// edits is identical.
    pub fn verify(&self, src: &str, dst: &str) -> bool {
        if src.len() != self.src_len || dst.len() != self.dst_len {
            return false;
        }
        let boundaries = self.edits.iter().all(|e| {
            src.is_char_boundary(e.src.start)
                && src.is_char_boundary(e.src.end)
                && dst.is_char_boundary(e.dst.start)
                && dst.is_char_boundary(e.dst.end)
        });
        if !boundaries {
            return false;
        }
        let (src, dst) = (src.as_bytes(), dst.as_bytes());
        let (mut src_at, mut dst_at) = (0usize, 0usize);
        for e in &self.edits {
            if src[src_at..e.src.start] != dst[dst_at..e.dst.start] {
                return false;
            }
            src_at = e.src.end;
            dst_at = e.dst.end;
        }
        src[src_at..] == dst[dst_at..]
    }

    /// Maps a range of dst back to src. A range that overlaps an edit grows
    /// to cover the whole edit in src. A deletion (an edit empty in dst)
    /// counts only when it falls strictly inside the range. The range is
    /// clamped to dst.
    pub fn map_back(&self, dst: Range<usize>) -> Range<usize> {
        map_range(&self.edits, self.dst_len, dst, |e| &e.dst, |e| &e.src)
    }

    /// Maps a range of src forward to dst, with the same rules as
    /// [`OffsetMap::map_back`].
    pub fn map_forward(&self, src: Range<usize>) -> Range<usize> {
        map_range(&self.edits, self.src_len, src, |e| &e.src, |e| &e.dst)
    }

    /// The same map for texts that have `by` more unchanged bytes in front,
    /// on both sides.
    pub fn shift(&self, by: usize) -> OffsetMap {
        OffsetMap {
            src_len: self.src_len + by,
            dst_len: self.dst_len + by,
            edits: self
                .edits
                .iter()
                .map(|e| Edit {
                    src: e.src.start + by..e.src.end + by,
                    dst: e.dst.start + by..e.dst.end + by,
                })
                .collect(),
        }
    }
}

fn map_range(
    edits: &[Edit],
    len: usize,
    range: Range<usize>,
    from: fn(&Edit) -> &Range<usize>,
    to: fn(&Edit) -> &Range<usize>,
) -> Range<usize> {
    let start = range.start.min(len);
    let end = range.end.clamp(start, len);
    let mapped_start = map_pos(edits, start, Side::Start, from, to);
    if start == end {
        return mapped_start..mapped_start;
    }
    let mapped_end = map_pos(edits, end, Side::End, from, to);
    mapped_start..mapped_end.max(mapped_start)
}

fn map_pos(
    edits: &[Edit],
    p: usize,
    side: Side,
    from: fn(&Edit) -> &Range<usize>,
    to: fn(&Edit) -> &Range<usize>,
) -> usize {
    // Ends of `from` never decrease, since edits are ordered and disjoint.
    let (idx, inside) = match side {
        Side::Start => {
            let idx = edits.partition_point(|e| from(e).end <= p);
            let inside = edits.get(idx).is_some_and(|e| from(e).start <= p);
            (idx, inside)
        }
        Side::End => {
            let idx = edits.partition_point(|e| from(e).end < p);
            let inside = edits.get(idx).is_some_and(|e| from(e).start < p);
            (idx, inside)
        }
    };
    if inside {
        let e = &edits[idx];
        return match side {
            Side::Start => to(e).start,
            Side::End => to(e).end,
        };
    }
    match idx.checked_sub(1).map(|i| &edits[i]) {
        Some(e) => to(e).end + (p - from(e).end),
        None => p,
    }
}
