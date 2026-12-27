//! Joins the maps of two rewrites in a row into one.

use std::ops::Range;

use super::{Edit, MapError, OffsetMap};

impl OffsetMap {
    /// Composes this map (src to middle) with `next` (middle to dst) into one
    /// map from src to dst. Edits of either map that overlap in the middle text
    /// become one edit.
    ///
    /// Maps that do not meet in the same middle text are a caller bug. A read
    /// goes on without its word positions rather than stopping, so the result is
    /// then [`OffsetMap::whole`], which still maps every range somewhere valid,
    /// and the bug is logged. [`OffsetMap::try_then`] returns it instead.
    pub fn then(&self, next: &OffsetMap) -> OffsetMap {
        self.try_then(next).unwrap_or_else(|error| {
            tracing::error!(%error, "composing offset maps failed, using one block");
            OffsetMap::whole(self.src_len, next.dst_len)
        })
    }

    /// [`OffsetMap::then`], refusing maps whose middle texts have different
    /// lengths.
    pub fn try_then(&self, next: &OffsetMap) -> Result<OffsetMap, MapError> {
        if self.dst_len != next.src_len {
            return Err(MapError::MiddleMismatch {
                first: self.dst_len,
                second: next.src_len,
            });
        }
        // Ranges of the middle text touched by either map, in order, each
        // with the edit's own extent on the outer side: an edit empty in the
        // middle (a deletion by `self`, an insertion by `next`) maps to an
        // empty range there and only its extent keeps it.
        let mut touched: Vec<Touched> = self
            .edits
            .iter()
            .map(|e| Touched {
                mid: e.dst.clone(),
                src: Some(e.src.clone()),
                dst: None,
            })
            .chain(next.edits.iter().map(|e| Touched {
                mid: e.src.clone(),
                src: None,
                dst: Some(e.dst.clone()),
            }))
            .collect();
        touched.sort_by_key(|t| (t.mid.start, t.mid.end));
        let mut clusters: Vec<Touched> = Vec::with_capacity(touched.len());
        for t in touched {
            match clusters.last_mut() {
                Some(last) if overlaps(&last.mid, &t.mid) => {
                    last.mid.end = last.mid.end.max(t.mid.end);
                    last.src = hull(last.src.take(), t.src);
                    last.dst = hull(last.dst.take(), t.dst);
                }
                _ => clusters.push(t),
            }
        }
        let edits: Vec<Edit> = clusters
            .into_iter()
            .map(|c| Edit {
                src: hull(Some(self.map_back(c.mid.clone())), c.src).unwrap_or_default(),
                dst: hull(Some(next.map_forward(c.mid)), c.dst).unwrap_or_default(),
            })
            .filter(|e| !(e.src.is_empty() && e.dst.is_empty()))
            .collect();
        OffsetMap::from_edits(self.src_len, next.dst_len, edits)
    }
}

/// A range of the middle text one edit touches, with the extents its
/// cluster's edits have in src (edits of the first map) and in dst (edits of
/// the second).
struct Touched {
    mid: Range<usize>,
    src: Option<Range<usize>>,
    dst: Option<Range<usize>>,
}

/// The smallest range covering both.
fn hull(a: Option<Range<usize>>, b: Option<Range<usize>>) -> Option<Range<usize>> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.start.min(b.start)..a.end.max(b.end)),
        (a, b) => a.or(b),
    }
}

/// Whether two ranges of the middle text, `a` sorted before `b`, belong to the
/// same composed edit: they share bytes, `b` is empty strictly inside `a`, or
/// both are empty at the same point (a deletion by the first map where the
/// second inserts). An empty `a` is never inside `b`, since it does not start
/// after it.
fn overlaps(a: &Range<usize>, b: &Range<usize>) -> bool {
    a.start.max(b.start) < a.end.min(b.end)
        || (b.is_empty() && a.start < b.start && b.start < a.end)
        || (a.is_empty() && b.is_empty() && a.start == b.start)
}
