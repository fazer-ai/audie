//! Putting text where the cursor is, by pasting it.

use audie_platform::{BEFORE_SENDING, PlatformError, SendKey};
use audie_user_text::UserText;

use crate::clipboard::Clipboard;
use crate::focus::{self, Field};
use crate::host::{Chord, Host, Role};

pub(crate) fn insert(
    host: &impl Host,
    clipboard: &Clipboard,
    text: &UserText,
    then: Option<SendKey>,
) -> Result<(), PlatformError> {
    if text.expose().is_empty() {
        return Ok(());
    }
    // First, because it can take a moment, and the focus is what it is when the keys go.
    host.open()?;
    let pasted = paste(host, clipboard, text);
    if let (Ok(target), Some(key)) = (&pasted, then) {
        // The text is there, so what comes next does not make it a failure.
        if let Err(error) = send(host, target.as_ref(), key) {
            tracing::warn!(%error, "the text was typed and not sent");
        }
    }
    host.close();
    pasted.map(drop)
}

/// Gives the window that took the text, when the app says which it is.
fn paste<H: Host>(
    host: &H,
    clipboard: &Clipboard,
    text: &UserText,
) -> Result<Option<H::Node>, PlatformError> {
    let field = focus::field(host).ok();
    let chord = chord(host, field.as_ref())?;
    let target = field.map(|field| field.window);
    clipboard.paste(host, chord, text, || still_in(host, target.as_ref()))?;
    Ok(target)
}

fn send<H: Host>(host: &H, target: Option<&H::Node>, key: SendKey) -> Result<(), PlatformError> {
    host.sleep(BEFORE_SENDING);
    still_in(host, target)?;
    host.press(match key {
        SendKey::Enter => Chord::Enter,
        SendKey::ModifierEnter => Chord::CtrlEnter,
    })
}

/// Keys go to whoever is in focus, so this runs right before pressing them. An app that does not say
/// where the focus is, before or now, does not stop them: many never do.
fn still_in<H: Host>(host: &H, target: Option<&H::Node>) -> Result<(), PlatformError> {
    let Ok(field) = focus::field(host) else {
        return Ok(());
    };
    if field.role == Role::Password {
        return Err(PlatformError::Protected);
    }
    if target.is_some_and(|target| *target != field.window) {
        return Err(PlatformError::Failed {
            detail: "another window came to the front".to_owned(),
        });
    }
    Ok(())
}

/// A terminal gives Ctrl+V to the program in it. One that does not say it is a terminal looks like
/// any other app that says nothing, and Shift+Insert pastes in all of them.
fn chord<H: Host>(host: &H, field: Option<&Field<H::Node>>) -> Result<Chord, PlatformError> {
    match field {
        Some(field) => match field.role {
            Role::Password => Err(PlatformError::Protected),
            Role::Terminal => Ok(Chord::CtrlShiftV),
            Role::Other if focus::is_text(host, field) => Ok(Chord::CtrlV),
            Role::Other => Ok(Chord::ShiftInsert),
        },
        None => Ok(Chord::ShiftInsert),
    }
}
