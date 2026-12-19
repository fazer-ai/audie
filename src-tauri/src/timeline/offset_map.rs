//! Maps a derived text (dst) back to the text it came from (src).
//!
//! A map is a list of [`Edit`]s: each says that the bytes `src` became the
//! bytes `dst`. Outside the edits both texts are identical byte for byte, so
//! every position there maps by a fixed offset. A range that touches an edit
//! maps to the whole edit, which is how "2026" spoken as four words comes
//! back as one block.

use std::ops::Range;

/// One edit: `src` became `dst`. Either side may be empty (an insertion or
/// a deletion), not both.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub src: Range<usize>,
    pub dst: Range<usize>,
}

/// Why [`OffsetMap::from_edits`] refused a list of edits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MapError {
    /// An edit has a range that ends before it starts.
    Inverted { index: usize },
    /// An edit reaches past the end of its text.
    OutOfBounds { index: usize },
    /// An edit starts before the previous one ends, in src or in dst.
    Overlap { index: usize },
    /// The unchanged text before this edit (or after the last one, with
    /// `index` equal to the number of edits) has different lengths in src
    /// and dst.
    LengthMismatch { index: usize },
}

impl std::fmt::Display for MapError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MapError::Inverted { index } => write!(f, "edit {index} has an inverted range"),
            MapError::OutOfBounds { index } => write!(f, "edit {index} is out of bounds"),
            MapError::Overlap { index } => write!(f, "edit {index} overlaps the previous one"),
            MapError::LengthMismatch { index } => {
                write!(f, "unchanged text before edit {index} differs in length")
            }
        }
    }
}

impl std::error::Error for MapError {}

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

    /// Builds a map from edits ordered by position. Edits empty on both
    /// sides are dropped. Checks the order, the overlaps and that the text
    /// between edits has the same length on both sides.
    pub fn from_edits(src_len: usize, dst_len: usize, edits: Vec<Edit>) -> Result<Self, MapError> {
        let edits: Vec<Edit> = edits
            .into_iter()
            .filter(|e| !(e.src.start == e.src.end && e.dst.start == e.dst.end))
            .collect();
        let (mut src_at, mut dst_at) = (0usize, 0usize);
        for (index, e) in edits.iter().enumerate() {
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
        }
        if src_len - src_at != dst_len - dst_at {
            return Err(MapError::LengthMismatch { index: edits.len() });
        }
        Ok(Self {
            src_len,
            dst_len,
            edits,
        })
    }

    pub fn src_len(&self) -> usize {
        self.src_len
    }

    pub fn dst_len(&self) -> usize {
        self.dst_len
    }

    pub fn edits(&self) -> &[Edit] {
        &self.edits
    }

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

    /// Composes this map (src to middle) with `next` (middle to dst) into
    /// one map from src to dst. Edits of either map that overlap in the
    /// middle text become one edit. When the middle lengths disagree (a
    /// caller bug), the result is [`OffsetMap::whole`], which still maps
    /// every range somewhere valid.
    pub fn then(&self, next: &OffsetMap) -> OffsetMap {
        if self.dst_len != next.src_len {
            debug_assert!(
                false,
                "composing maps over different middle texts: {} and {}",
                self.dst_len, next.src_len
            );
            return OffsetMap::whole(self.src_len, next.dst_len);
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
        match OffsetMap::from_edits(self.src_len, next.dst_len, edits) {
            Ok(map) => map,
            Err(err) => {
                debug_assert!(false, "composed map is invalid: {err}");
                OffsetMap::whole(self.src_len, next.dst_len)
            }
        }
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

/// Whether two ranges of the middle text belong to the same composed edit:
/// they share bytes, an empty one sits strictly inside the other, or both
/// are empty at the same point (a deletion by the first map where the
/// second inserts).
fn overlaps(a: &Range<usize>, b: &Range<usize>) -> bool {
    let inside = |p: usize, r: &Range<usize>| r.start < p && p < r.end;
    a.start.max(b.start) < a.end.min(b.end)
        || (a.is_empty() && b.is_empty() && a.start == b.start)
        || (a.is_empty() && inside(a.start, b))
        || (b.is_empty() && inside(b.start, a))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(src: Range<usize>, dst: Range<usize>) -> Edit {
        Edit { src, dst }
    }

    /// Builds the map of replacing each `(from, to)` once, left to right,
    /// with `to` found in the text.
    fn replace(src: &str, pairs: &[(&str, &str)]) -> (String, OffsetMap) {
        let mut out = String::new();
        let mut edits = Vec::new();
        let mut at = 0;
        for (from, to) in pairs {
            let found = at + src[at..].find(from).expect("pattern in text");
            out.push_str(&src[at..found]);
            let dst_start = out.len();
            out.push_str(to);
            edits.push(edit(found..found + from.len(), dst_start..out.len()));
            at = found + from.len();
        }
        out.push_str(&src[at..]);
        let map = OffsetMap::from_edits(src.len(), out.len(), edits).unwrap();
        (out, map)
    }

    #[test]
    fn identity_maps_every_range_to_itself() {
        let map = OffsetMap::identity(10);
        assert!(map.verify("0123456789", "0123456789"));
        assert_eq!(map.map_back(2..5), 2..5);
        assert_eq!(map.map_back(0..10), 0..10);
        assert_eq!(map.map_back(7..20), 7..10);
    }

    #[test]
    fn from_edits_rejects_overlap() {
        let err = OffsetMap::from_edits(10, 10, vec![edit(0..4, 0..4), edit(3..6, 4..7)]);
        assert_eq!(err, Err(MapError::Overlap { index: 1 }));
        let err = OffsetMap::from_edits(10, 10, vec![edit(0..4, 0..4), edit(4..6, 3..5)]);
        assert_eq!(err, Err(MapError::Overlap { index: 1 }));
    }

    #[test]
    fn from_edits_rejects_bad_order_bounds_and_lengths() {
        // Out of order is an overlap with the previous edit.
        let err = OffsetMap::from_edits(10, 10, vec![edit(5..6, 5..6), edit(1..2, 1..2)]);
        assert_eq!(err, Err(MapError::Overlap { index: 1 }));
        let err = OffsetMap::from_edits(10, 10, vec![edit(8..12, 8..12)]);
        assert_eq!(err, Err(MapError::OutOfBounds { index: 0 }));
        #[allow(clippy::reversed_empty_ranges)]
        let err = OffsetMap::from_edits(10, 10, vec![edit(5..3, 5..3)]);
        assert_eq!(err, Err(MapError::Inverted { index: 0 }));
        // Unchanged text before the edit: 2 bytes in src, 3 in dst.
        let err = OffsetMap::from_edits(10, 11, vec![edit(2..4, 3..5)]);
        assert_eq!(err, Err(MapError::LengthMismatch { index: 0 }));
        // Unchanged tail: 6 bytes in src, 5 in dst.
        let err = OffsetMap::from_edits(10, 9, vec![edit(2..4, 2..5)]);
        assert_eq!(err, Err(MapError::LengthMismatch { index: 1 }));
        assert!(OffsetMap::from_edits(10, 11, vec![edit(2..4, 2..5)]).is_ok());
    }

    #[test]
    fn from_edits_drops_empty_edits() {
        let map = OffsetMap::from_edits(4, 4, vec![edit(2..2, 2..2)]).unwrap();
        assert!(map.is_identity());
    }

    #[test]
    fn verify_checks_the_unchanged_text() {
        let (dst, map) = replace("Em 2026 vamos.", &[("2026", "dois mil e vinte e seis")]);
        assert_eq!(dst, "Em dois mil e vinte e seis vamos.");
        assert!(map.verify("Em 2026 vamos.", &dst));
        assert!(!map.verify("Em 2026 vamos!", &dst));
        assert!(!map.verify("Em 2026 vamos.", "Em dois mil e vinte e seis vamos!"));
        assert!(!map.verify("Em 2026 vamos", &dst));
        // An edit boundary inside a character fails.
        let map = OffsetMap::from_edits(3, 3, vec![edit(0..1, 0..1)]).unwrap();
        assert!(!map.verify("é!", "é!"));
    }

    #[test]
    fn map_back_expands_to_the_edit() {
        let src = "Em 2026 vamos.";
        let (dst, map) = replace(src, &[("2026", "dois mil e vinte e seis")]);
        let block = &src[map.map_back(3..7)];
        assert_eq!(block, "2026");
        // Each spoken word inside the edit maps to the whole block.
        for word in ["dois", "mil", "vinte", "seis"] {
            let at = dst.find(word).unwrap();
            let back = map.map_back(at..at + word.len());
            assert_eq!(&src[back], "2026", "{word}");
        }
        // Words outside the edit map by offset.
        let at = dst.find("vamos").unwrap();
        assert_eq!(&src[map.map_back(at..at + 5)], "vamos");
        assert_eq!(&src[map.map_back(0..2)], "Em");
        // A range that spans the edit and the next word.
        let from = dst.find("seis").unwrap();
        let to = dst.find("vamos").unwrap() + 5;
        assert_eq!(&src[map.map_back(from..to)], "2026 vamos");
    }

    #[test]
    fn map_back_takes_deletions_only_inside_the_range() {
        // "a-b" with the hyphen deleted: "ab".
        let map = OffsetMap::from_edits(3, 2, vec![edit(1..2, 1..1)]).unwrap();
        assert_eq!(map.map_back(0..1), 0..1);
        assert_eq!(map.map_back(1..2), 2..3);
        assert_eq!(map.map_back(0..2), 0..3);
        assert_eq!(map.map_back(1..1), 2..2);
    }

    #[test]
    fn map_back_of_an_insertion_is_its_position() {
        // "ab" with "xyz" inserted between: "axyzb".
        let map = OffsetMap::from_edits(2, 5, vec![edit(1..1, 1..4)]).unwrap();
        assert_eq!(map.map_back(1..4), 1..1);
        assert_eq!(map.map_back(2..3), 1..1);
        assert_eq!(map.map_back(0..5), 0..2);
        assert_eq!(map.map_back(4..5), 1..2);
    }

    #[test]
    fn map_forward_mirrors_map_back() {
        let src = "O Dr. Silva chegou.";
        let (dst, map) = replace(src, &[("Dr.", "doutor")]);
        assert_eq!(&dst[map.map_forward(2..5)], "doutor");
        assert_eq!(&dst[map.map_forward(6..11)], "Silva");
    }

    #[test]
    fn then_composes_and_maps_through_both() {
        let a = "Chega às 14h30 hoje.";
        let (b, ab) = replace(a, &[("14h30", "catorze horas e 30")]);
        let (c, bc) = replace(&b, &[("e 30", "e trinta minutos")]);
        let ac = ab.then(&bc);
        assert!(ac.verify(a, &c));
        let at = c.find("trinta").unwrap();
        assert_eq!(&a[ac.map_back(at..at + 6)], "14h30");
        let at = c.find("hoje").unwrap();
        assert_eq!(&a[ac.map_back(at..at + 4)], "hoje");
    }

    #[test]
    fn then_is_associative() {
        let a = "Em 2026, o IBGE e o Dr. Silva.";
        let (b, ab) = replace(a, &[("2026", "dois mil e vinte e seis"), ("Dr.", "Dr")]);
        let (c, bc) = replace(&b, &[("IBGE", "I B G E"), ("Dr", "doutor")]);
        let (d, cd) = replace(&c, &[("vinte e seis", "vinte-e-seis"), ("B G", "bê gê")]);
        let left = ab.then(&bc).then(&cd);
        let right = ab.then(&bc.then(&cd));
        assert_eq!(left, right);
        assert!(left.verify(a, &d));
        for start in 0..=d.len() {
            for end in start..=d.len() {
                assert_eq!(left.map_back(start..end), right.map_back(start..end));
            }
        }
        let at = d.find("gê").unwrap();
        assert_eq!(&a[left.map_back(at..at + "gê".len())], "IBGE");
        let at = d.find("doutor").unwrap();
        assert_eq!(&a[left.map_back(at..at + 6)], "Dr.");
    }

    #[test]
    fn then_drops_an_insertion_deleted_later() {
        let ab = OffsetMap::from_edits(2, 5, vec![edit(1..1, 1..4)]).unwrap();
        let bc = OffsetMap::from_edits(5, 2, vec![edit(1..4, 1..1)]).unwrap();
        assert!(ab.then(&bc).is_identity());
    }

    #[test]
    fn then_keeps_a_deletion_and_an_insertion() {
        // "a-b" to "ab": a deletion, empty in the middle text.
        let deletion = OffsetMap::from_edits(3, 2, vec![edit(1..2, 1..1)]).unwrap();
        assert_eq!(deletion.then(&OffsetMap::identity(2)), deletion);
        assert_eq!(OffsetMap::identity(3).then(&deletion), deletion);
        // "ab" to "axyzb": an insertion, empty in the middle text of the
        // composition with an identity before it.
        let insertion = OffsetMap::from_edits(2, 5, vec![edit(1..1, 1..4)]).unwrap();
        assert_eq!(OffsetMap::identity(2).then(&insertion), insertion);
        assert_eq!(insertion.then(&OffsetMap::identity(5)), insertion);
        // A deletion then an insertion at the same point become one
        // replacement: "-" became "xyz".
        let both = deletion.then(&insertion);
        assert_eq!(both.edits(), [edit(1..2, 1..4)]);
        assert!(both.verify("a-b", "axyzb"));
        assert_eq!(both.map_back(2..3), 1..2);
        assert_eq!(both.map_back(0..5), 0..3);
    }

    /// Applies random non-overlapping replacements (insertions, deletions
    /// and substitutions) to `src`, with the map that records them.
    fn random_edit(src: &str, seed: &mut u64) -> (String, OffsetMap) {
        let mut next = |n: usize| {
            *seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((*seed >> 33) as usize) % n.max(1)
        };
        let mut out = String::new();
        let mut edits = Vec::new();
        let mut at = 0;
        while at <= src.len() {
            let skip = next(4);
            let end = (at + skip).min(src.len());
            out.push_str(&src[at..end]);
            at = end;
            let removed = next(3).min(src.len() - at);
            let inserted = ["", "x", "yz", "abc"][next(4)];
            if removed > 0 || !inserted.is_empty() {
                let dst_start = out.len();
                out.push_str(inserted);
                edits.push(edit(at..at + removed, dst_start..out.len()));
            }
            at += removed;
            if at == src.len() {
                break;
            }
        }
        let map = OffsetMap::from_edits(src.len(), out.len(), edits).unwrap();
        assert!(map.verify(src, &out));
        (out, map)
    }

    #[test]
    fn then_of_random_maps_verifies_and_is_associative() {
        let mut seed = 7;
        for _ in 0..500 {
            let a = "the quick brown fox jumps".to_string();
            let (b, ab) = random_edit(&a, &mut seed);
            let (c, bc) = random_edit(&b, &mut seed);
            let (d, cd) = random_edit(&c, &mut seed);
            let left = ab.then(&bc).then(&cd);
            let right = ab.then(&bc.then(&cd));
            assert!(left.verify(&a, &d), "{a:?} {b:?} {c:?} {d:?}");
            assert!(right.verify(&a, &d), "{a:?} {b:?} {c:?} {d:?}");
            for start in 0..=d.len() {
                for end in start..=d.len() {
                    let (l, r) = (left.map_back(start..end), right.map_back(start..end));
                    assert!(l.start <= l.end && l.end <= a.len());
                    assert!(r.start <= r.end && r.end <= a.len());
                }
            }
        }
    }

    #[test]
    fn then_with_identity_keeps_the_map() {
        let (_, map) = replace("Em 2026 vamos.", &[("2026", "dois mil")]);
        assert_eq!(OffsetMap::identity(14).then(&map), map);
        assert_eq!(map.then(&OffsetMap::identity(map.dst_len())), map);
    }

    #[test]
    fn shift_adds_unchanged_text_in_front() {
        let (dst, map) = replace("2026 vamos", &[("2026", "dois mil")]);
        let shifted = map.shift(3);
        assert!(shifted.verify("Em 2026 vamos", &format!("Em {dst}")));
        assert_eq!(shifted.map_back(3..7), 3..7);
    }

    #[test]
    fn whole_maps_everything_to_everything() {
        let map = OffsetMap::whole(5, 9);
        assert_eq!(map.map_back(2..3), 0..5);
        assert!(OffsetMap::whole(0, 0).is_identity());
    }
}
