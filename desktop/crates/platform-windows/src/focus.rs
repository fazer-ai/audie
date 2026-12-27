//! What the field in focus says through UI Automation.

use audie_platform::Surroundings;
use audie_user_text::UserText;

use crate::host::{Silence, Tree};
use crate::lines;

/// How far up the selection is looked for. In a page the focus may be on a link, and the selection
/// belongs to the document.
const LEVELS: usize = 14;

/// Firefox joins the paragraphs of a page with nothing in between, and a copy of the same text does
/// not.
const GLUES_PARAGRAPHS: &str = "Gecko";

/// How much text is asked for on each side of the cursor: a few words are enough to choose a space
/// and a capital.
const CONTEXT: i32 = 200;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Selected {
    Text {
        text: UserText,
        process: Option<u32>,
    },
    Protected,
    Silent(Silence),
}

pub(crate) fn selection(tree: &impl Tree) -> Selected {
    find_selection(tree).unwrap_or_else(Selected::Silent)
}

fn find_selection(tree: &impl Tree) -> Result<Selected, Silence> {
    let focused = tree.focused()?;
    if tree.is_password(&focused)? {
        return Ok(Selected::Protected);
    }
    if tree.framework(&focused).as_deref() == Some(GLUES_PARAGRAPHS) {
        return Err(Silence::Nothing);
    }
    let mut silence = Silence::Unknown;
    let mut current = Some(focused);
    for _ in 0..LEVELS {
        let Some(element) = current else { break };
        match tree.selected_text(&element) {
            Ok(text) => {
                let text = UserText::new(lines::from_app(&text));
                if !text.is_blank() {
                    let process = tree.process(&element);
                    return Ok(Selected::Text { text, process });
                }
                silence = Silence::Nothing;
            }
            // Every other question would wait as much.
            Err(Silence::TimedOut) => return Err(Silence::TimedOut),
            Err(_) => {}
        }
        current = tree.parent(&element);
    }
    Err(silence)
}

/// Whether the field in focus is a password. A field that does not say is taken for one that is not:
/// most apps that say nothing here have no such field in focus.
pub(crate) fn is_protected(tree: &impl Tree) -> bool {
    tree.focused()
        .and_then(|element| tree.is_password(&element))
        .unwrap_or(false)
}

pub(crate) fn surroundings(tree: &impl Tree) -> Option<Surroundings> {
    let element = tree.focused().ok()?;
    if tree.is_password(&element).ok()? {
        return None;
    }
    let (before, after) = tree.around(&element, CONTEXT).ok()?;
    Some(Surroundings {
        before: UserText::new(lines::from_app(&before)),
        after: UserText::new(lines::from_app(&after)),
    })
}
