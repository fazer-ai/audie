//! What the field in focus says through accessibility.

use std::ops::Range;

use audie_platform::Surroundings;
use audie_user_text::UserText;

use crate::host::{Desktop, Silence, Tree};

const SECURE_FIELD: &str = "AXSecureTextField";

/// Fields that are certainly not passwords when their subrole does not say so.
const TEXT_ROLES: [&str; 3] = ["AXTextArea", "AXTextField", "AXComboBox"];

/// How far up the selection of a page is looked for: Safari puts it on the page, above the element
/// in focus.
const PAGE_LEVELS: usize = 4;

/// How much text is asked for on each side of the cursor, in UTF-16 units: a few words are enough
/// to choose a space and a capital.
const CONTEXT: usize = 200;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Selected {
    Text {
        text: UserText,
        process: Option<u32>,
    },
    Protected,
    Silent(Silence),
}

pub(crate) fn selection<H: Tree>(host: &H) -> Selected {
    let focused = match host.focused() {
        Ok(element) => element,
        Err(silence) => return Selected::Silent(silence),
    };
    if is_secure(host, &focused) {
        return Selected::Protected;
    }
    let silence = match host.selected_text(&focused) {
        Ok(text) if !text.is_blank() => return found(host, text, &focused),
        Ok(_) => Silence::Nothing,
        Err(silence) => silence,
    };
    let mut current = Some(focused);
    for _ in 0..PAGE_LEVELS {
        let Some(element) = current else { break };
        match host.marked_text(&element) {
            Ok(text) if !text.is_blank() => return found(host, text, &element),
            Err(Silence::TimedOut) => return Selected::Silent(Silence::TimedOut),
            Ok(_) | Err(_) => {}
        }
        current = host.parent(&element);
    }
    Selected::Silent(silence)
}

fn found<H: Tree>(host: &H, text: UserText, element: &H::Element) -> Selected {
    Selected::Text {
        text,
        process: host.process(element),
    }
}

/// Whether text may be a password if it goes to, or comes from, the field in focus.
///
/// A browser that is not exposing the page answers with something vague. Then the secure keyboard
/// tells, but it cannot tell alone: Terminal may keep it on for ordinary text, and an app in the
/// background can leave it on.
pub(crate) fn is_protected<H: Tree + Desktop>(host: &H) -> bool {
    match host.focused() {
        Ok(element) => holds_password(host, &element),
        Err(_) => host.secure_input(),
    }
}

/// The text on each side of the cursor. Empty at the ends of the field.
pub(crate) fn surroundings<H: Tree + Desktop>(host: &H) -> Option<Surroundings> {
    let element = host.focused().ok()?;
    if holds_password(host, &element) {
        return None;
    }
    let selected = host.selected_range(&element).ok()?;
    let start = selected.start.saturating_sub(CONTEXT);
    let before = text_in(host, &element, start..selected.start)?;
    // Past the end some apps give an error instead of what there is. Not knowing what follows is
    // still better than losing what comes before.
    let after = host.length(&element).ok().and_then(|length| {
        let end = length.min(selected.end.saturating_add(CONTEXT));
        text_in(host, &element, selected.end..end)
    });
    Some(Surroundings {
        before,
        after: after.unwrap_or_default(),
    })
}

fn text_in<H: Tree>(host: &H, element: &H::Element, range: Range<usize>) -> Option<UserText> {
    if range.is_empty() {
        return Some(UserText::default());
    }
    let text = host.text_in(element, range).ok()?;
    // A cut in the middle of an emoji leaves a replacement character.
    let whole = text.expose().trim_matches(char::REPLACEMENT_CHARACTER);
    Some(UserText::new(whole))
}

fn holds_password<H: Tree + Desktop>(host: &H, element: &H::Element) -> bool {
    if is_secure(host, element) {
        return true;
    }
    host.secure_input()
        && !host
            .role(element)
            .is_some_and(|role| TEXT_ROLES.contains(&role.as_str()))
}

fn is_secure<H: Tree>(host: &H, element: &H::Element) -> bool {
    host.subrole(element).as_deref() == Some(SECURE_FIELD)
}
