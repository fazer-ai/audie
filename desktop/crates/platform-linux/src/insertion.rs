//! Putting text where the cursor is, by pasting it.

use audie_platform::{BEFORE_SENDING, PlatformError, SendKey};
use audie_user_text::UserText;

use crate::clipboard::Clipboard;
use crate::focus;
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
    let pasted = chord(host).and_then(|chord| clipboard.paste(host, chord, text));
    if let (Ok(()), Some(key)) = (&pasted, then) {
        host.sleep(BEFORE_SENDING);
        // The text is there, so what comes next does not make it a failure.
        if let Err(error) = host.press(match key {
            SendKey::Enter => Chord::Enter,
            SendKey::ModifierEnter => Chord::CtrlEnter,
        }) {
            tracing::warn!(%error, "the text was typed and not sent");
        }
    }
    host.close();
    pasted
}

/// A terminal gives Ctrl+V to the program in it. One that does not say it is a terminal looks like
/// any other app that says nothing, and Shift+Insert pastes in all of them.
fn chord(host: &impl Host) -> Result<Chord, PlatformError> {
    match focus::field(host) {
        Ok(field) => match field.role {
            Role::Password => Err(PlatformError::Protected),
            Role::Terminal => Ok(Chord::CtrlShiftV),
            Role::Other if focus::is_text(host, &field) => Ok(Chord::CtrlV),
            Role::Other => Ok(Chord::ShiftInsert),
        },
        Err(_) => Ok(Chord::ShiftInsert),
    }
}
