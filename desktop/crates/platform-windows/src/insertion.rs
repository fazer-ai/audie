//! Putting text where the cursor is, by pasting it.

use audie_platform::{BEFORE_SENDING, PlatformError, SendKey};
use audie_user_text::UserText;

use crate::clipboard::{self, Clipboard};
use crate::host::{Host, Window};
use crate::keys::{self, Shortcut};
use crate::reach;

pub(crate) fn insert(
    host: &impl Host,
    clipboard: &Clipboard,
    text: &UserText,
    then: Option<SendKey>,
) -> Result<(), PlatformError> {
    if text.expose().is_empty() {
        return Ok(());
    }
    let target = host.front_window().ok_or_else(|| PlatformError::Failed {
        detail: "no window is in front".to_owned(),
    })?;
    reach::check(host, &target)?;
    if host.is_protected() {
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

fn send(host: &impl Host, target: &Window, key: SendKey) -> Result<(), PlatformError> {
    host.sleep(BEFORE_SENDING);
    clipboard::in_front(host, target)?;
    let shortcut = match key {
        SendKey::Enter => Shortcut::Enter,
        SendKey::ModifierEnter => Shortcut::ControlEnter,
    };
    keys::press(host, shortcut)
}
