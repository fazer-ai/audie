//! Putting text where the cursor is, by pasting it.

use audie_platform::{BEFORE_SENDING, PlatformError, SendKey};
use audie_user_text::UserText;

use crate::clipboard::{self, Clipboard};
use crate::host::{App, Host};
use crate::{focus, keys};

pub(crate) fn insert(
    host: &impl Host,
    clipboard: &Clipboard,
    text: &UserText,
    then: Option<SendKey>,
) -> Result<(), PlatformError> {
    if text.expose().is_empty() {
        return Ok(());
    }
    let target = host.front_app().ok_or_else(|| PlatformError::Failed {
        detail: "no app is in front".to_owned(),
    })?;
    if focus::is_protected(host) {
        return Err(PlatformError::Protected);
    }
    clipboard.paste_into(host, &target, text)?;
    // The text is there, so what comes next does not make it a failure.
    if let Some(key) = then
        && let Err(error) = send(host, &target, key)
    {
        tracing::warn!(%error, "the text was typed and not sent");
    }
    Ok(())
}

fn send(host: &impl Host, target: &App, key: SendKey) -> Result<(), PlatformError> {
    host.sleep(BEFORE_SENDING);
    clipboard::in_front(host, target)?;
    keys::enter(host, key == SendKey::ModifierEnter)
}
