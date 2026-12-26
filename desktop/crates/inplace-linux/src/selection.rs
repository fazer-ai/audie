//! The selection of an app, as the stretches of text of the objects it goes through.
//!
//! In a browser it is a tree: the text of a page has one [`EMBEDDED`] character for each paragraph,
//! and each paragraph has its own text and its own selection. In LibreOffice it is a row: one object
//! per paragraph, and the one in focus is only the last.

use std::ops::Range;

use crate::host::{Answer, Deadline, Host, Node, Silence, Tree};
use crate::letters::{EMBEDDED, Leaf, Letters};

/// How deep the objects of a page are followed.
const DEEPEST: usize = 64;

/// `text`, placed in the objects selected in `node`. `None` when the selection is not that text.
pub(crate) fn placed(
    host: &impl Host,
    node: &Node,
    text: &str,
    deadline: &Deadline,
) -> Answer<Option<Letters>> {
    let Some(range) = host.selection(node)? else {
        return Ok(None);
    };
    let mut walk = Walk {
        host,
        deadline,
        leaves: Vec::new(),
    };
    walk.gather(node, range, DEEPEST)?;
    let mut leaves = walk.leaves;
    if let Some(letters) = Letters::place(text, &leaves) {
        return Ok(Some(letters));
    }
    read_past(host, &mut leaves, text)?;
    if let Some(letters) = Letters::place(text, &leaves) {
        return Ok(Some(letters));
    }
    let leaves = around(host, node, deadline)?;
    Ok(Letters::place(text, &leaves))
}

struct Walk<'a, H> {
    host: &'a H,
    deadline: &'a Deadline,
    leaves: Vec<Leaf>,
}

impl<H: Host> Walk<'_, H> {
    /// Adds what `range` of `node` has. `i32::MAX` ends it where the text does.
    fn gather(&mut self, node: &Node, range: Range<i32>, deeper: usize) -> Answer<()> {
        if self.deadline.passed(self.host) {
            return Err(Silence::TimedOut);
        }
        let text = self.host.text(node, range.clone())?;
        let pieces: Vec<&str> = text.split(EMBEDDED).collect();
        let last = pieces.len() - 1;
        let mut from = range.start;
        for (i, piece) in pieces.iter().enumerate() {
            let length = piece.chars().count();
            if length > 0 {
                self.leaves.push(Leaf {
                    node: node.clone(),
                    start: from,
                    text: (*piece).to_owned(),
                    selected: length,
                });
            }
            from = from.saturating_add(i32::try_from(length).unwrap_or(i32::MAX));
            if i < last && deeper > 0 {
                // Only the first and the last thing selected can be so in part.
                let whole = i > 0 && (i + 1 < last || !pieces[last].is_empty());
                self.inside(node, from, whole, deeper - 1)?;
            }
            from = from.saturating_add(1);
        }
        Ok(())
    }

    /// What is selected of the object at `offset`. An object with no text, an image, adds nothing.
    fn inside(&mut self, node: &Node, offset: i32, whole: bool, deeper: usize) -> Answer<()> {
        let added = self.host.embedded(node, offset).and_then(|child| {
            let part = if whole {
                None
            } else {
                self.host.selection(&child)?
            };
            self.gather(&child, part.unwrap_or(0..i32::MAX), deeper)
        });
        match added {
            Err(Silence::Gone | Silence::Refused) => Ok(()),
            other => other,
        }
    }
}

/// Reads on after the end of each leaf, as far as a selection that Chromium cut short can go.
fn read_past(tree: &impl Tree, leaves: &mut [Leaf], text: &str) -> Answer<()> {
    if !text.chars().any(|c| c.len_utf16() > 1) {
        return Ok(());
    }
    for leaf in leaves {
        let cut = leaf.text.chars().filter(|c| c.len_utf16() > 1).count();
        let (Ok(read), Ok(cut)) = (i32::try_from(leaf.selected), i32::try_from(cut)) else {
            continue;
        };
        if cut > 0 {
            let end = leaf.start.saturating_add(read);
            let until = end.saturating_add(cut).min(tree.length(&leaf.node)?);
            if until > end {
                leaf.text.push_str(&tree.text(&leaf.node, end..until)?);
            }
        }
    }
    Ok(())
}

/// The selection of `node` and of the objects beside it, for as long as each has one.
fn around(host: &impl Host, node: &Node, deadline: &Deadline) -> Answer<Vec<Leaf>> {
    let Some(parent) = host.parent(node)? else {
        return Ok(Vec::new());
    };
    let beside = host.children(&parent)?;
    let Some(at) = beside.iter().position(|n| n == node) else {
        return Ok(Vec::new());
    };
    let selected = |nodes: &mut dyn Iterator<Item = &Node>| -> Answer<Vec<(Node, Range<i32>)>> {
        let mut found = Vec::new();
        for node in nodes {
            if deadline.passed(host) {
                return Err(Silence::TimedOut);
            }
            match host.selection(node) {
                Ok(Some(range)) => found.push((node.clone(), range)),
                Ok(None) | Err(Silence::Gone | Silence::Refused) => break,
                Err(Silence::TimedOut) => return Err(Silence::TimedOut),
            }
        }
        Ok(found)
    };
    let mut row = selected(&mut beside[..at].iter().rev())?;
    row.reverse();
    row.extend(selected(&mut beside[at..].iter())?);
    let mut walk = Walk {
        host,
        deadline,
        leaves: Vec::new(),
    };
    for (node, range) in row {
        walk.gather(&node, range, DEEPEST)?;
    }
    Ok(walk.leaves)
}
