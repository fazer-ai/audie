//! Command with a letter, pressed as a person would.

use std::time::Duration;

use audie_platform::PlatformError;

use crate::host::{Clock, KeyEvent, Keyboard, Letter, NotPosted};

const COMMAND: u16 = 55;
const ENTER: u16 = 36;

/// For apps that look at the keyboard instead of at the event.
const HOLD: Duration = Duration::from_millis(50);

const RELEASE_TIMEOUT: Duration = Duration::from_secs(1);
const RELEASE_POLL: Duration = Duration::from_millis(10);

/// Waits until the keys of the shortcut that started this are up, because with them down the app
/// gets another shortcut instead. Whoever keeps holding them gets the keys anyway.
pub(crate) fn wait_for_release(host: &(impl Keyboard + Clock)) {
    let deadline = host.now() + RELEASE_TIMEOUT;
    while host.modifiers_held() && host.now() < deadline {
        host.sleep(RELEASE_POLL);
    }
}

pub(crate) fn press(host: &(impl Keyboard + Clock), letter: Letter) -> Result<(), PlatformError> {
    let code = host.key_for(letter).unwrap_or(match letter {
        Letter::C => 8,
        Letter::V => 9,
    });
    chord(host, code)
}

/// Enter, alone or with Command.
pub(crate) fn enter(
    host: &(impl Keyboard + Clock),
    with_command: bool,
) -> Result<(), PlatformError> {
    if with_command {
        return chord(host, ENTER);
    }
    let post = |down| {
        host.post(KeyEvent {
            code: ENTER,
            down,
            command: false,
        })
    };
    post(true).and_then(|()| post(false)).map_err(failed)
}

fn chord(host: &(impl Keyboard + Clock), code: u16) -> Result<(), PlatformError> {
    let post = |code, down, command| {
        host.post(KeyEvent {
            code,
            down,
            command,
        })
    };
    post(COMMAND, true, true).map_err(failed)?;
    let pressed = post(code, true, true).and_then(|()| post(code, false, true));
    host.sleep(HOLD);
    // Also after a failure: Command left down would turn everything typed next into shortcuts.
    post(COMMAND, false, false).and(pressed).map_err(failed)
}

fn failed(_: NotPosted) -> PlatformError {
    PlatformError::Failed {
        detail: "the key events could not be made".to_owned(),
    }
}
