//! What the field in focus says through AT-SPI.

use std::collections::VecDeque;
use std::ops::Range;
use std::time::{Duration, Instant};

use audie_platform::Surroundings;
use audie_user_text::UserText;

use crate::host::{Answer, Clock, Role, Silence, Tree};

/// For the whole search. Each call has a limit of its own, but a tree has any number of calls.
const SEARCH_TIME: Duration = Duration::from_millis(600);

/// GTK 4 cannot look for the focus itself, so its window is walked. Its editor has about 200.
const MOST_OBJECTS: usize = 1500;

/// How much text is asked for on each side of the cursor: a few words are enough to choose a space
/// and a capital.
const CONTEXT: i32 = 200;

/// Stands in the text of an object where another object is: a paragraph, a link, an image.
const EMBEDDED: char = '\u{FFFC}';

/// The object in focus.
pub(crate) struct Field<N> {
    node: N,
    /// The one it is in, which stays the same while the person does not go to another.
    pub(crate) window: N,
    pub(crate) role: Role,
}

pub(crate) fn field<H: Tree + Clock>(host: &H) -> Answer<Field<H::Node>> {
    let deadline = host.now() + SEARCH_TIME;
    let (window, node) = in_focus(host, deadline)?;
    let role = host.role(&node)?;
    Ok(Field { node, window, role })
}

/// The window and the object in focus in it.
fn in_focus<H: Tree + Clock>(host: &H, deadline: Instant) -> Answer<(H::Node, H::Node)> {
    let mut silence = Silence::Refused;
    for app in host.apps()? {
        let windows = match host.children(&app) {
            Ok(windows) => windows,
            Err(reason) => {
                silence = worst(silence, reason);
                continue;
            }
        };
        for window in windows {
            if host.now() >= deadline {
                return Err(Silence::TimedOut);
            }
            if !host.states(&window).is_ok_and(|states| states.active) {
                continue;
            }
            if let Ok(Some(node)) = host.find_focused(&window) {
                return Ok((window, node));
            }
            match walk(host, window.clone(), deadline) {
                Ok(node) => return Ok((window, node)),
                Err(reason) => silence = worst(silence, reason),
            }
        }
    }
    Err(silence)
}

fn walk<H: Tree + Clock>(host: &H, window: H::Node, deadline: Instant) -> Answer<H::Node> {
    let mut left = VecDeque::from([window]);
    for _ in 0..MOST_OBJECTS {
        let Some(node) = left.pop_front() else {
            return Err(Silence::Refused);
        };
        if host.now() >= deadline {
            return Err(Silence::TimedOut);
        }
        let Ok(states) = host.states(&node) else {
            continue;
        };
        if states.focused {
            return Ok(node);
        }
        // A window with no part on screen yet still has its text inside.
        if states.showing || states.active {
            left.extend(host.children(&node).unwrap_or_default());
        }
    }
    Err(Silence::TimedOut)
}

fn worst(a: Silence, b: Silence) -> Silence {
    if a == Silence::TimedOut { a } else { b }
}

/// What the field says is selected.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Selected {
    /// All of it, as one piece of text.
    Text(UserText),
    /// Nothing, from an app whose word on it can be taken.
    Nothing,
    /// Editors that draw their own text, PDF viewers and pages say that nothing is selected, or
    /// that something is, spread over other objects.
    Vague,
}

pub(crate) fn selected<H: Tree>(host: &H, field: &Field<H::Node>) -> Selected {
    match host.selected(&field.node) {
        Ok(Some(range)) => match host.text(&field.node, range) {
            Ok(text) if !text.is_blank() && !text.expose().contains(EMBEDDED) => {
                Selected::Text(text)
            }
            Ok(_) | Err(_) => Selected::Vague,
        },
        Ok(None) if is_gtk(host, field) => Selected::Nothing,
        Ok(None) | Err(_) => Selected::Vague,
    }
}

pub(crate) fn process<H: Tree>(host: &H, field: &Field<H::Node>) -> Option<u32> {
    host.process(&field.node).ok()
}

/// Whether the object has a cursor in text, and so pastes with Ctrl+V.
pub(crate) fn is_text<H: Tree>(host: &H, field: &Field<H::Node>) -> bool {
    host.caret(&field.node).is_ok()
}

/// The text on each side of the cursor. Empty at the ends of the field.
pub(crate) fn surroundings<H: Tree + Clock>(host: &H) -> Option<Surroundings> {
    let field = field(host).ok()?;
    if field.role == Role::Password {
        return None;
    }
    let cut = match host.selected(&field.node) {
        Ok(Some(range)) => range,
        Ok(None) | Err(_) => {
            let caret = host.caret(&field.node).ok()?;
            caret..caret
        }
    };
    let length = host.length(&field.node).ok()?;
    // Some apps answer -1 for a cursor that is not in this object.
    if cut.start < 0 || cut.end > length || cut.start > cut.end {
        return None;
    }
    let before = text_in(host, &field, (cut.start - CONTEXT).max(0)..cut.start)?;
    let after = text_in(host, &field, cut.end..(cut.end + CONTEXT).min(length))?;
    // In a rich editor the text is inside other objects, and this one only holds their places.
    if before.expose().ends_with(EMBEDDED) || after.expose().starts_with(EMBEDDED) {
        return None;
    }
    Some(Surroundings {
        before: UserText::new(before.expose().rsplit(EMBEDDED).next().unwrap_or_default()),
        after: UserText::new(after.expose().split(EMBEDDED).next().unwrap_or_default()),
    })
}

fn text_in<H: Tree>(host: &H, field: &Field<H::Node>, range: Range<i32>) -> Option<UserText> {
    if range.is_empty() {
        return Some(UserText::default());
    }
    host.text(&field.node, range).ok()
}

/// LibreOffice draws with GTK and names itself, so it is not one of these.
pub(crate) fn is_gtk<H: Tree>(host: &H, field: &Field<H::Node>) -> bool {
    host.toolkit(&field.node)
        .is_ok_and(|toolkit| toolkit.eq_ignore_ascii_case("gtk"))
}
