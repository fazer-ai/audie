use std::ops::Range;

/// Most words written that may be spoken as one, and most words spoken for them.
const MOST_UNITS: usize = 4;
const MOST_SPOKEN: usize = 8;

/// What joining one more word costs, in phonemes, so that words are only joined when it shows.
const JOIN_COST: usize = 1;

/// Which words written each word spoken belongs to.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Groups {
    /// Runs of words written, together all of them. Usually one word each.
    pub(super) units: Vec<Range<usize>>,
    /// The group of each word spoken.
    pub(super) of_spoken: Vec<usize>,
}

impl Groups {
    /// Pairs `spoken`, the phonemes of a passage word by word, with the `units` words written in it.
    ///
    /// The same number pairs one to one. If not, `alone` (the words spoken for each word by itself)
    /// tells: by its counts, and when they do not add up either, by the phonemes, which finds the
    /// words espeak-ng runs together ("for a"). With nothing to go by, the passage is one group.
    pub(super) fn pair(spoken: &[String], units: usize, alone: &[Vec<String>]) -> Self {
        if spoken.len() == units {
            return Self::one_each(units, (0..units).collect());
        }
        if alone.len() == units {
            if alone.iter().map(Vec::len).sum::<usize>() == spoken.len() {
                let of_spoken = alone.iter().enumerate();
                let of_spoken = of_spoken.flat_map(|(unit, w)| std::iter::repeat_n(unit, w.len()));
                return Self::one_each(units, of_spoken.collect());
            }
            if let Some(aligned) = Self::align(spoken, alone) {
                return aligned;
            }
        }
        Self {
            units: std::iter::once(0..units).collect(),
            of_spoken: vec![0; spoken.len()],
        }
    }

    fn one_each(units: usize, of_spoken: Vec<usize>) -> Self {
        Self {
            units: (0..units).map(|unit| unit..unit + 1).collect(),
            of_spoken,
        }
    }

    /// The cheapest way to cut both sides into runs that pair up. A pair costs the phonemes that
    /// differ between its words alone and in the passage.
    fn align(spoken: &[String], alone: &[Vec<String>]) -> Option<Self> {
        let (units, words) = (alone.len(), spoken.len());
        // For the first `u` words written and `w` spoken: the lowest cost, and the last pair of it.
        let mut best = vec![vec![None::<(usize, usize, usize)>; words + 1]; units + 1];
        best[0][0] = Some((0, 0, 0));
        for unit in 0..units {
            for word in 0..=words {
                let Some((so_far, ..)) = best[unit][word] else {
                    continue;
                };
                for taken in 1..=MOST_UNITS.min(units - unit) {
                    let by_itself = bare(alone[unit..unit + taken].iter().flatten());
                    for said in 0..=MOST_SPOKEN.min(words - word) {
                        // Silence only pairs with silence.
                        if (said == 0) != by_itself.is_empty() {
                            continue;
                        }
                        let here = bare(&spoken[word..word + said]);
                        let cost = so_far + edits(&by_itself, &here) + JOIN_COST * (taken - 1);
                        let slot = &mut best[unit + taken][word + said];
                        if slot.is_none_or(|(lowest, ..)| cost < lowest) {
                            *slot = Some((cost, taken, said));
                        }
                    }
                }
            }
        }

        let mut pairs = Vec::new();
        let (mut unit, mut word) = (units, words);
        while unit > 0 {
            let (_, taken, said) = best[unit][word]?;
            pairs.push((unit - taken..unit, said));
            unit -= taken;
            word -= said;
        }
        pairs.reverse();
        let of_spoken = pairs.iter().enumerate();
        let of_spoken = of_spoken.flat_map(|(group, (_, said))| std::iter::repeat_n(group, *said));
        Some(Self {
            of_spoken: of_spoken.collect(),
            units: pairs.into_iter().map(|(units, _)| units).collect(),
        })
    }
}

/// Phonemes with no stress or length, which change the most from alone to in a passage.
fn bare<'a>(words: impl IntoIterator<Item = &'a String>) -> Vec<char> {
    let phonemes = words.into_iter().flat_map(|word| word.chars());
    phonemes
        .filter(|ch| !matches!(ch, 'ˈ' | 'ˌ' | 'ː'))
        .collect()
}

/// The edit distance between `a` and `b`.
fn edits(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, from) in a.iter().enumerate() {
        let mut diagonal = std::mem::replace(&mut row[0], i + 1);
        for (j, to) in b.iter().enumerate() {
            let changed = diagonal + usize::from(from != to);
            diagonal = row[j + 1];
            row[j + 1] = changed.min(row[j] + 1).min(diagonal + 1);
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(list: &str) -> Vec<String> {
        list.split_whitespace().map(str::to_owned).collect()
    }

    fn alone(list: &[&str]) -> Vec<Vec<String>> {
        list.iter().map(|word| words(word)).collect()
    }

    #[test]
    fn the_same_number_pairs_one_to_one() {
        let groups = Groups::pair(&words("a b"), 2, &[]);
        assert_eq!(groups.units, [0..1, 1..2]);
        assert_eq!(groups.of_spoken, [0, 1]);
    }

    #[test]
    fn a_word_read_as_several_takes_all_of_them() {
        let groups = Groups::pair(
            &words("ɪn twˈɛnti sˈɪks hˈi"),
            3,
            &alone(&["ɪn", "twˈɛnti sˈɪks", "hˈi"]),
        );
        assert_eq!(groups.units, [0..1, 1..2, 2..3]);
        assert_eq!(groups.of_spoken, [0, 1, 1, 2]);
    }

    #[test]
    fn a_word_with_no_sound_takes_none() {
        let groups = Groups::pair(&words("ɐ bˈi"), 3, &alone(&["ɐ", "", "bˈi"]));
        assert_eq!(groups.of_spoken, [0, 2]);
    }

    #[test]
    fn words_run_together_are_found_by_their_phonemes() {
        // "the number of the items for a remote server"
        let groups = Groups::pair(
            &words("ðə nˈʌmbəɹ ʌvðɪ ˈItəmz fɔːɹɐ ɹɪmˈOt sˈɜːvəɹ"),
            9,
            &alone(&[
                "ðˈə",
                "nˈʌmbəɹ",
                "ˈʌv",
                "ðˈə",
                "ˈItəmz",
                "fˈɔːɹ",
                "ˈA",
                "ɹɪmˈOt",
                "sˈɜːvəɹ",
            ]),
        );
        assert_eq!(groups.units, [0..1, 1..2, 2..4, 4..5, 5..7, 7..8, 8..9]);
        assert_eq!(groups.of_spoken, [0, 1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn with_nothing_to_go_by_the_passage_is_one_group() {
        let one = |groups: Groups| {
            assert_eq!((groups.units.len(), &groups.units[0]), (1, &(0..3)));
            assert_eq!(groups.of_spoken, [0, 0]);
        };
        one(Groups::pair(&words("a b"), 3, &[]));
        one(Groups::pair(&words("a b"), 3, &alone(&["a"])));
        // Sounds alone and none in the passage do not pair.
        one(Groups::pair(&words("a b"), 3, &alone(&["", "", ""])));
    }
}
