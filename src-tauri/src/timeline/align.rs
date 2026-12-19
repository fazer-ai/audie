//! Maps a spoken text back to its source when no rule recorded how one
//! became the other.
//!
//! This is the second of the three layers that map the text an engine
//! speaks back to the text of the chunk (see [`map_spoken`]): the map the
//! rules recorded, checked; then [`align_words`]; then the whole run as one
//! edit.

use std::ops::Range;

use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

use super::{Edit, OffsetMap};

/// Below this share of the source's tokens anchored, the alignment is
/// refused: too little is known to place the rest.
const MIN_ANCHORED: f64 = 0.6;

/// Above this many token pairs, the alignment is refused rather than run
/// (a chunk is a sentence, far below it).
const MAX_CELLS: usize = 4_000_000;

/// The map from `dst` back to `src` for a run of spoken text, in three
/// layers:
/// 1. `recorded`, when it describes `src` becoming `dst` ([`OffsetMap::verify`]);
/// 2. else [`align_words`];
/// 3. else one edit for the whole run, so every word maps to the run.
pub fn map_spoken(src: &str, dst: &str, recorded: Option<OffsetMap>) -> OffsetMap {
    if let Some(map) = recorded.filter(|map| map.verify(src, dst)) {
        return map;
    }
    if src == dst {
        return OffsetMap::identity(src.len());
    }
    if let Some(map) = align_words(src, dst) {
        log::debug!(
            "Spoken text map: aligned by words ({} bytes into {} bytes)",
            src.len(),
            dst.len()
        );
        return map;
    }
    log::debug!(
        "Spoken text map: one block for the run ({} bytes into {} bytes)",
        src.len(),
        dst.len()
    );
    OffsetMap::whole(src.len(), dst.len())
}

/// A map from `dst` back to `src` found by aligning their words: the
/// longest common sequence of alphanumeric tokens, compared without case or
/// accents, anchors the two texts, and what lies between two anchors and
/// differs becomes one edit. `None` when fewer than 60% of the tokens of
/// `src` anchor.
pub fn align_words(src: &str, dst: &str) -> Option<OffsetMap> {
    let src_tokens = tokens(src);
    let dst_tokens = tokens(dst);
    if src_tokens.is_empty() {
        return None;
    }
    let anchors = common_tokens(&src_tokens, &dst_tokens)?;
    if (anchors.len() as f64) < MIN_ANCHORED * src_tokens.len() as f64 {
        return None;
    }
    let mut edits = Vec::new();
    let (mut src_at, mut dst_at) = (0usize, 0usize);
    for (i, j) in anchors {
        let (s, d) = (&src_tokens[i].range, &dst_tokens[j].range);
        push_difference(src, dst, src_at..s.start, dst_at..d.start, &mut edits);
        // The same token, maybe in another case or with other accents.
        push_difference(src, dst, s.clone(), d.clone(), &mut edits);
        src_at = s.end;
        dst_at = d.end;
    }
    push_difference(src, dst, src_at..src.len(), dst_at..dst.len(), &mut edits);
    let map = OffsetMap::from_edits(src.len(), dst.len(), edits).ok()?;
    map.verify(src, dst).then_some(map)
}

pub(crate) struct Token {
    pub(crate) range: Range<usize>,
    pub(crate) key: String,
}

/// The alphanumeric runs of `text`, each with a key folded for comparison:
/// lowercase, without combining marks.
pub(crate) fn tokens(text: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut start = None;
    let mut push = |start: usize, end: usize| {
        let key = text[start..end]
            .nfd()
            .filter(|c| !is_combining_mark(*c))
            .flat_map(char::to_lowercase)
            .collect();
        out.push(Token {
            range: start..end,
            key,
        });
    };
    for (i, c) in text.char_indices() {
        let word = c.is_alphanumeric() || is_combining_mark(c);
        match (word, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                push(s, i);
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        push(s, text.len());
    }
    out
}

/// Index pairs of a longest common subsequence of the two token lists, in
/// order. `None` when the lists are too long to compare.
pub(crate) fn common_tokens(a: &[Token], b: &[Token]) -> Option<Vec<(usize, usize)>> {
    let (n, m) = (a.len(), b.len());
    if n.checked_mul(m)? > MAX_CELLS {
        return None;
    }
    // lengths[i][j]: LCS of a[i..] and b[j..].
    let width = m + 1;
    let mut lengths = vec![0u32; (n + 1) * width];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lengths[i * width + j] = if a[i].key == b[j].key {
                lengths[(i + 1) * width + j + 1] + 1
            } else {
                lengths[(i + 1) * width + j].max(lengths[i * width + j + 1])
            };
        }
    }
    let mut pairs = Vec::with_capacity(lengths[0] as usize);
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if a[i].key == b[j].key {
            pairs.push((i, j));
            i += 1;
            j += 1;
        } else if lengths[(i + 1) * width + j] >= lengths[i * width + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    Some(pairs)
}

/// Pushes the edit from `src[s]` to `dst[d]` without the text both share at
/// the start and at the end, or nothing when they are equal.
pub(crate) fn push_difference(
    src: &str,
    dst: &str,
    s: Range<usize>,
    d: Range<usize>,
    edits: &mut Vec<Edit>,
) {
    let (a, b) = (&src[s.clone()], &dst[d.clone()]);
    if a == b {
        return;
    }
    let prefix: usize = a
        .chars()
        .zip(b.chars())
        .take_while(|(x, y)| x == y)
        .map(|(x, _)| x.len_utf8())
        .sum();
    let (a_rest, b_rest) = (&a[prefix..], &b[prefix..]);
    let suffix: usize = a_rest
        .chars()
        .rev()
        .zip(b_rest.chars().rev())
        .take_while(|(x, y)| x == y)
        .map(|(x, _)| x.len_utf8())
        .sum();
    edits.push(Edit {
        src: s.start + prefix..s.end - suffix,
        dst: d.start + prefix..d.end - suffix,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn back<'a>(map: &OffsetMap, src: &'a str, dst: &str, word: &str) -> &'a str {
        let at = dst.find(word).expect("word in dst");
        &src[map.map_back(at..at + word.len())]
    }

    #[test]
    fn an_expanded_number_maps_back_to_the_digits() {
        let src = "Em 2026 vamos.";
        let dst = "Em dois mil e vinte e seis vamos.";
        let map = align_words(src, dst).unwrap();
        assert!(map.verify(src, dst));
        for word in ["dois", "mil", "vinte", "seis"] {
            assert_eq!(back(&map, src, dst, word), "2026", "{word}");
        }
        assert_eq!(back(&map, src, dst, "vamos"), "vamos");
        assert_eq!(back(&map, src, dst, "Em"), "Em");
    }

    #[test]
    fn case_and_accents_do_not_break_an_anchor() {
        let src = "O Dr. Silva chegou.";
        let dst = "o doutor silva Chegou.";
        let map = align_words(src, dst).unwrap();
        assert!(map.verify(src, dst));
        assert_eq!(back(&map, src, dst, "doutor"), "Dr.");
        assert_eq!(back(&map, src, dst, "silva"), "Silva");
        let map = align_words("Já é hora.", "Ja e hora.").unwrap();
        assert_eq!(map.map_back(0..2), 0..3);
    }

    #[test]
    fn refuses_below_sixty_percent_anchored() {
        assert!(align_words("um dois três quatro cinco", "um dois seis sete oito").is_none());
        assert!(align_words("um dois três quatro cinco", "um dois três seis sete").is_some());
        assert!(align_words("", "algo").is_none());
    }

    #[test]
    fn map_spoken_takes_the_layers_in_order() {
        let src = "Em 2026 vamos.";
        let dst = "Em dois mil e vinte e seis vamos.";
        // A recorded map that verifies is kept as is.
        let recorded = OffsetMap::from_edits(
            src.len(),
            dst.len(),
            vec![Edit {
                src: 3..7,
                dst: 3..26,
            }],
        )
        .unwrap();
        assert_eq!(map_spoken(src, dst, Some(recorded.clone())), recorded);
        // One that does not is replaced by the alignment.
        let wrong = OffsetMap::whole(src.len(), dst.len());
        let map = map_spoken(src, dst, Some(OffsetMap::identity(5)));
        assert_ne!(map, wrong);
        assert_eq!(back(&map, src, dst, "vinte"), "2026");
        // Nothing to align: the whole run.
        let map = map_spoken("ABC", "xyz", None);
        assert_eq!(map, OffsetMap::whole(3, 3));
        assert!(map_spoken("igual", "igual", None).is_identity());
    }
}
