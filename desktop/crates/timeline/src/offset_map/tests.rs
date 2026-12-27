use proptest::prelude::*;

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
    #[expect(
        clippy::reversed_empty_ranges,
        reason = "the inverted range is the case under test"
    )]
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
    // Dropped edits still count in the index of an error.
    let err = OffsetMap::from_edits(4, 4, vec![edit(1..1, 1..1), edit(3..9, 3..9)]);
    assert_eq!(err, Err(MapError::OutOfBounds { index: 1 }));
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

#[test]
fn maps_that_do_not_meet_are_refused_or_become_one_block() {
    let (first, second) = (OffsetMap::identity(3), OffsetMap::identity(4));
    assert_eq!(
        first.try_then(&second),
        Err(MapError::MiddleMismatch {
            first: 3,
            second: 4
        })
    );
    assert_eq!(first.then(&second), OffsetMap::whole(3, 4));
}

/// One step of a rewrite: characters kept, characters removed, text put in
/// their place.
type Step = (usize, usize, String);

fn steps() -> impl Strategy<Value = Vec<Step>> {
    prop::collection::vec((0usize..4, 0usize..3, "[xé😀]{0,3}"), 0..10)
}

/// Applies the steps to `src`, with the map that records them. Insertions,
/// deletions and substitutions, some of them touching each other.
fn rewrite(src: &str, steps: &[Step]) -> (String, OffsetMap) {
    let mut left = src.chars();
    let mut out = String::new();
    let mut edits = Vec::new();
    for (keep, remove, insert) in steps {
        out.extend(left.by_ref().take(*keep));
        let start = src.len() - left.as_str().len();
        left.by_ref().take(*remove).for_each(drop);
        let end = src.len() - left.as_str().len();
        edits.push(edit(start..end, out.len()..out.len() + insert.len()));
        out.push_str(insert);
    }
    out.push_str(left.as_str());
    let map = OffsetMap::from_edits(src.len(), out.len(), edits).unwrap();
    (out, map)
}

fn ranges(len: usize) -> impl Iterator<Item = Range<usize>> {
    (0..=len).flat_map(move |start| (start..=len).map(move |end| start..end))
}

fn contains(outer: &Range<usize>, inner: &Range<usize>) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

proptest! {
    #[test]
    fn a_recorded_rewrite_verifies(src in "[abç🎉]{0,20}", steps in steps()) {
        let (dst, map) = rewrite(&src, &steps);
        prop_assert!(map.verify(&src, &dst));
    }

    #[test]
    fn mapped_ranges_are_valid_and_monotonic(src in "[abç🎉]{0,12}", steps in steps()) {
        let (dst, map) = rewrite(&src, &steps);
        for range in ranges(dst.len()) {
            let back = map.map_back(range.clone());
            prop_assert!(back.start <= back.end && back.end <= src.len());
            if dst.is_char_boundary(range.start) && dst.is_char_boundary(range.end) {
                prop_assert!(src.get(back.clone()).is_some(), "{:?} splits a character", back);
            }
            // A longer range never maps to less.
            if range.end < dst.len() {
                prop_assert!(contains(&map.map_back(range.start..range.end + 1), &back));
            }
        }
    }

    /// Unchanged text round trips, byte by byte.
    #[test]
    fn text_outside_the_edits_maps_both_ways(src in "[abç🎉]{0,20}", steps in steps()) {
        let (dst, map) = rewrite(&src, &steps);
        for at in 0..dst.len() {
            if map.edits().iter().any(|e| e.dst.contains(&at)) {
                continue;
            }
            let back = map.map_back(at..at + 1);
            prop_assert_eq!(&src.as_bytes()[back.clone()], &dst.as_bytes()[at..at + 1]);
            prop_assert_eq!(map.map_forward(back), at..at + 1);
        }
    }

    #[test]
    fn a_composition_describes_the_outer_texts(
        a in "[abç🎉]{0,12}",
        (first, second, third) in (steps(), steps(), steps()),
    ) {
        let (b, ab) = rewrite(&a, &first);
        let (c, bc) = rewrite(&b, &second);
        let (d, cd) = rewrite(&c, &third);
        let left = ab.try_then(&bc).and_then(|ac| ac.try_then(&cd));
        let right = bc.try_then(&cd).and_then(|bd| ab.try_then(&bd));
        prop_assert!(left.is_ok_and(|map| map.verify(&a, &d)));
        prop_assert!(right.is_ok_and(|map| map.verify(&a, &d)));
    }

    /// Composing may join edits, so it may give more than one map after the
    /// other does, never less.
    #[test]
    fn a_composition_covers_both_steps(a in "[abç🎉]{0,12}", (first, second) in (steps(), steps())) {
        let (b, ab) = rewrite(&a, &first);
        let (c, bc) = rewrite(&b, &second);
        let ac = ab.then(&bc);
        for range in ranges(c.len()).filter(|range| !range.is_empty()) {
            let steps = ab.map_back(bc.map_back(range.clone()));
            let composed = ac.map_back(range);
            prop_assert!(contains(&composed, &steps), "{:?} misses {:?}", composed, steps);
        }
    }

    /// The list of edits may change, since two insertions at one point become
    /// one, but not where a range maps.
    #[test]
    fn identity_changes_no_map(src in "[abç🎉]{0,12}", steps in steps()) {
        let (dst, map) = rewrite(&src, &steps);
        let before = OffsetMap::identity(src.len()).then(&map);
        let after = map.then(&OffsetMap::identity(dst.len()));
        for range in ranges(dst.len()) {
            let back = map.map_back(range.clone());
            prop_assert_eq!(before.map_back(range.clone()), back.clone());
            prop_assert_eq!(after.map_back(range), back);
        }
    }

    #[test]
    fn shifting_moves_every_range(src in "[abç🎉]{0,12}", steps in steps(), front in "[aé]{0,5}") {
        let (dst, map) = rewrite(&src, &steps);
        let (by, shifted) = (front.len(), map.shift(front.len()));
        let (long_src, long_dst) = (format!("{front}{src}"), format!("{front}{dst}"));
        prop_assert!(shifted.verify(&long_src, &long_dst));
        for range in ranges(dst.len()) {
            let back = map.map_back(range.clone());
            let moved = shifted.map_back(range.start + by..range.end + by);
            prop_assert_eq!(moved, back.start + by..back.end + by);
        }
    }
}
