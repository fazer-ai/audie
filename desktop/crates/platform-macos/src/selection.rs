//! Reading the selection: accessibility first, and a copy when the app does not say.

use std::time::Duration;

use audie_platform::{Access, PlatformError, Selection};

use crate::access;
use crate::clipboard::Clipboard;
use crate::focus::{self, Selected};
use crate::host::{Host, Silence};

/// Some apps only say what is selected once the keys of the shortcut have settled.
const RETRIES: [Duration; 3] = [
    Duration::ZERO,
    Duration::from_millis(40),
    Duration::from_millis(90),
];

pub(crate) fn read(host: &impl Host, clipboard: &Clipboard) -> Result<Selection, PlatformError> {
    if access::level(host) == Access::Denied {
        return Err(PlatformError::NotAllowed);
    }
    // Before anything that waits: this is the app the user asked to read.
    let target = host.front_app();
    let mut silence = Silence::Nothing;
    for delay in RETRIES {
        host.sleep(delay);
        match focus::selection(host) {
            Selected::Text { text, process } => return Ok(Selection { text, process }),
            Selected::Protected => return Err(PlatformError::Protected),
            Selected::Silent(reason) => silence = reason,
        }
        if silence == Silence::TimedOut {
            break;
        }
    }
    // "Nothing selected" is not trusted either: editors that draw their own text say it always.
    let target = target.ok_or(PlatformError::NothingSelected)?;
    match clipboard.copy_from(host, &target)? {
        Some(text) => Ok(Selection {
            text,
            process: Some(target.process),
        }),
        None if silence == Silence::TimedOut => Err(PlatformError::TimedOut),
        None => Err(PlatformError::NothingSelected),
    }
}
