//! Which place in the app each letter of the text being read has.
//!
//! The text comes from a copy and the places from the accessibility tree, and the two differ in
//! blanks: a browser copies an empty line between paragraphs and describes none. So letters are
//! matched and blanks are not. Anything else that differs, and the text is not the selection.

use std::fmt;
use std::ops::Range;

use audie_user_text::Redacted;

use crate::host::Node;

/// Stands for an object inside the text.
pub(crate) const EMBEDDED: char = '\u{fffc}';
/// Firefox counts in UTF-16 and puts one of these after each character that takes two units.
const FILLER: char = '\u{feff}';

/// Not in the text as it is copied.
pub(crate) fn is_artifact(c: char) -> bool {
    c == EMBEDDED || c == FILLER
}

fn is_letter(c: char) -> bool {
    !c.is_whitespace() && !is_artifact(c)
}

/// A stretch of the text of one object.
#[derive(Clone, PartialEq)]
pub(crate) struct Leaf {
    pub(crate) node: Node,
    /// Where `text` starts in the object, in the app's offsets.
    pub(crate) start: i32,
    pub(crate) text: String,
    /// How much of `text` the app says is selected, in characters. What comes after it is there for
    /// Chromium, whose selections end one character early for each emoji in them.
    pub(crate) selected: usize,
}

impl fmt::Debug for Leaf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Leaf")
            .field("node", &self.node)
            .field("start", &self.start)
            .field("text", &Redacted(&self.text))
            .field("selected", &self.selected)
            .finish()
    }
}

impl Leaf {
    /// How long the bullet or the number of a list item is, in characters. A browser has it in the
    /// text of the item and leaves it out of a copy.
    fn marker(&self) -> usize {
        let word: Vec<char> = self
            .text
            .chars()
            .take_while(|c| !c.is_whitespace())
            .collect();
        let is_marker = match word.as_slice() {
            [bullet] => !bullet.is_alphanumeric(),
            [number @ .., '.' | ')'] => number.iter().all(|c| c.is_alphanumeric()),
            _ => false,
        };
        if self.start == 0 && is_marker {
            word.len()
        } else {
            0
        }
    }
}

/// A stretch of one object, in its offsets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Run {
    pub(crate) node: Node,
    pub(crate) range: Range<i32>,
}

/// The text being read, placed in the app.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Letters {
    nodes: Vec<Node>,
    /// By UTF-16 unit of the text: which node, and the offset in it. `None` at a blank.
    at: Vec<Option<(usize, i32)>>,
}

impl Letters {
    /// `None` when the leaves are not `text`.
    pub(crate) fn place(text: &str, leaves: &[Leaf]) -> Option<Self> {
        let mut at = vec![None; text.encode_utf16().count()];
        let mut letters = {
            let mut unit = 0;
            text.chars()
                .map(move |c| {
                    let from = unit;
                    unit += c.len_utf16();
                    (c, from..unit)
                })
                .filter(|(c, _)| is_letter(*c))
                .peekable()
        };
        for (index, leaf) in leaves.iter().enumerate() {
            let marker = leaf.marker();
            let copied = {
                let mut ahead = letters.clone();
                leaf.text
                    .chars()
                    .take(marker)
                    .filter(|c| is_letter(*c))
                    .all(|c| ahead.next().is_some_and(|(letter, _)| letter == c))
            };
            let skipped = if copied { 0 } else { marker };
            for (i, (offset, c)) in (leaf.start..).zip(leaf.text.chars()).enumerate() {
                if i < skipped || !is_letter(c) {
                    continue;
                }
                match letters.next_if(|(letter, _)| *letter == c) {
                    Some((_, units)) => at[units].fill(Some((index, offset))),
                    None if i < leaf.selected => return None,
                    None => break,
                }
            }
        }
        (letters.next().is_none() && at.iter().any(Option::is_some)).then(|| Self {
            nodes: leaves.iter().map(|l| l.node.clone()).collect(),
            at,
        })
    }

    /// Where a UTF-16 range of the text is, one run per object.
    pub(crate) fn runs(&self, range: Range<u32>) -> Vec<Run> {
        let range = range.start as usize..(range.end as usize).min(self.at.len());
        let mut runs: Vec<(usize, Range<i32>)> = Vec::new();
        for &(leaf, offset) in self.at.get(range).into_iter().flatten().flatten() {
            match runs.last_mut() {
                Some((last, run)) if *last == leaf => run.end = offset + 1,
                _ => runs.push((leaf, offset..offset + 1)),
            }
        }
        runs.into_iter()
            .map(|(leaf, range)| Run {
                node: self.nodes[leaf].clone(),
                range,
            })
            .collect()
    }

    pub(crate) fn nodes(&self) -> &[Node] {
        &self.nodes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(name: &str) -> Node {
        Node {
            bus: ":1.1".into(),
            path: name.into(),
        }
    }

    fn leaf(name: &str, start: i32, text: &str) -> Leaf {
        Leaf {
            node: node(name),
            start,
            text: text.into(),
            selected: text.chars().count(),
        }
    }

    fn run(name: &str, range: Range<i32>) -> Run {
        Run {
            node: node(name),
            range,
        }
    }

    #[test]
    fn letters_are_found_across_objects_whatever_the_blanks_between_them() {
        let letters = Letters::place(
            "Um dia.\n\nOutro  dia.",
            &[leaf("a", 10, "Um dia."), leaf("b", 0, "Outro dia.")],
        )
        .unwrap();
        assert_eq!(letters.runs(3..7), [run("a", 13..17)]);
        assert_eq!(letters.runs(16..20), [run("b", 6..10)]);
        assert_eq!(letters.runs(0..14), [run("a", 10..17), run("b", 0..5)]);
        // The blanks between them are in no object.
        assert_eq!(letters.runs(7..9), []);
        assert_eq!(letters.runs(16..900), [run("b", 6..10)]);
    }

    #[test]
    fn a_word_split_by_a_link_is_in_two_objects() {
        let letters = Letters::place("foobar", &[leaf("p", 4, "foo"), leaf("a", 0, "bar")]);
        assert_eq!(
            letters.unwrap().runs(0..6),
            [run("p", 4..7), run("a", 0..3)]
        );
    }

    #[test]
    fn firefox_puts_a_filler_after_each_emoji() {
        let letters = Letters::place("oi 😀 sim", &[leaf("p", 0, "oi 😀\u{feff} sim")]).unwrap();
        // The emoji takes two units here, and two offsets there.
        assert_eq!(letters.runs(3..5), [run("p", 3..4)]);
        assert_eq!(letters.runs(6..9), [run("p", 6..9)]);
    }

    #[test]
    fn a_text_that_is_not_the_selection_has_no_place() {
        let p = [leaf("p", 0, "one two")];
        assert_eq!(Letters::place("one", &p), None);
        assert_eq!(Letters::place("one two three", &p), None);
        assert_eq!(Letters::place("one ten", &p), None);
        assert_eq!(Letters::place("  ", &[leaf("p", 0, " ")]), None);
    }

    #[test]
    fn a_selection_that_ends_early_takes_what_comes_after_it() {
        let chromium = Leaf {
            selected: 6,
            ..leaf("p", 0, "a 😀 fim")
        };
        let letters = Letters::place("a 😀 fim", std::slice::from_ref(&chromium)).unwrap();
        assert_eq!(letters.runs(5..8), [run("p", 4..7)]);
        // What was only looked at does not have to be in the text.
        assert!(Letters::place("a 😀 fi", &[chromium]).is_some());
    }

    #[test]
    fn the_marker_of_a_list_item_is_not_in_the_copy() {
        let items = [leaf("a", 0, "• um"), leaf("b", 0, "12. dois")];
        let letters = Letters::place("um\ndois", &items).unwrap();
        assert_eq!(letters.runs(0..2), [run("a", 2..4)]);
        assert_eq!(letters.runs(3..7), [run("b", 4..8)]);
        // Chromium has it in an object of its own.
        let apart = [leaf("m", 0, "• "), leaf("a", 0, "um")];
        assert!(Letters::place("um", &apart).is_some());
        // One that was typed is copied like any word.
        let typed = Letters::place("- um\n1. dois", &[leaf("p", 0, "- um 1. dois")]);
        assert_eq!(typed.unwrap().runs(0..4), [run("p", 0..4)]);
        // In the middle of an object it is not a marker.
        assert_eq!(Letters::place("um", &[leaf("a", 3, "• um")]), None);
    }

    #[test]
    fn the_text_of_a_leaf_does_not_print() {
        assert!(!format!("{:?}", leaf("p", 0, "segredo")).contains("segredo"));
    }
}
