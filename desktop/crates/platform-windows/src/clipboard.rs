//! The clipboard, borrowed: whatever goes on it comes off, and what the user had goes back.
//!
//! Who wrote last is told by the number Windows gives the clipboard, or by a mark on what this app
//! writes. When it changed in a way that was not expected, somebody else wrote. Then the clipboard is
//! neither read nor restored: losing the old contents is bad, but writing over what the user has just
//! copied is worse.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use audie_platform::PlatformError;
use audie_user_text::UserText;

use crate::formats;
use crate::host::{BoardError, Contents, Host, Seen, State, Window};
use crate::keys::{self, Shortcut};
use crate::reach;

/// A copy that lands after this is not read, and stays in the place of what the user had: from then on
/// it looks the same as a copy of their own, so nothing is put back over it.
const COPY_TIMEOUT: Duration = Duration::from_secs(1);
const COPY_POLL: Duration = Duration::from_millis(10);

/// How long pasted text stays. The key press is only queued, and an app that gets to it after the
/// restore pastes the old contents.
const PASTE_STAYS: Duration = Duration::from_secs(1);

/// How long another app may keep the clipboard open before it is given up on.
const BUSY_TIMEOUT: Duration = Duration::from_millis(500);
const BUSY_POLL: Duration = Duration::from_millis(5);

const WRITE_ATTEMPTS: usize = 3;

/// What has to go back after a paste.
struct Owed {
    contents: Contents,
    /// Of the clipboard with our text. When it changes, the clipboard is no longer ours.
    state: State,
    due: Instant,
}

/// One transaction at a time. Two at once would each take the other's text for the user's.
#[derive(Default)]
pub(crate) struct Clipboard {
    owed: Mutex<Option<Owed>>,
}

impl Clipboard {
    /// Waits for the last paste to be over and gives the clipboard back.
    pub(crate) fn settle(&self, host: &impl Host) {
        drop(self.settled(host));
    }

    fn settled(&self, host: &impl Host) -> MutexGuard<'_, Option<Owed>> {
        let mut slot = self.owed.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(owed) = slot.take() {
            host.sleep(owed.due.saturating_duration_since(host.now()));
            give_back(host, &owed.contents, owed.state);
        }
        slot
    }

    /// Copies what is selected in `target`. `None` when it copied no text.
    pub(crate) fn copy_from(
        &self,
        host: &impl Host,
        target: &Window,
    ) -> Result<Option<UserText>, PlatformError> {
        let _alone = self.settled(host);
        keys::wait_for_release(host);
        in_front(host, target)?;
        let saved = when_free(host, || host.contents())?;
        // Saving a large clipboard takes time, and the user may have moved to another window.
        in_front(host, target)?;
        let shortcut = if reach::may_hold_a_terminal(host, target) {
            Shortcut::CopyNearTerminal
        } else {
            Shortcut::Copy
        };
        let pressed = keys::press(host, shortcut);
        let copied = wait_for_copy(host, target, saved.sequence, pressed.is_ok());
        if copied.sequence != saved.sequence {
            give_back(host, &saved.value, State::Numbered(copied.sequence));
        }
        pressed.and(copied.text)
    }

    /// Pastes `text` in `target`. What the clipboard had goes back on the next [`Self::settle`].
    pub(crate) fn paste_into(
        &self,
        host: &impl Host,
        target: &Window,
        text: &UserText,
    ) -> Result<(), PlatformError> {
        let mut slot = self.settled(host);
        keys::wait_for_release(host);
        in_front(host, target)?;
        let (contents, state) = lend(host, text)?;
        let shortcut = if reach::is_terminal(target) {
            Shortcut::PasteInTerminal
        } else {
            Shortcut::Paste
        };
        let pasted = in_front(host, target).and_then(|()| keys::press(host, shortcut));
        if pasted.is_ok() {
            *slot = Some(Owed {
                contents,
                state,
                due: host.now() + PASTE_STAYS,
            });
        } else {
            give_back(host, &contents, state);
        }
        pasted
    }
}

/// Puts `text` on the clipboard. Gives what was there and the state it left.
fn lend(host: &impl Host, text: &UserText) -> Result<(Contents, State), PlatformError> {
    let text = formats::from_text(text);
    for _ in 0..WRITE_ATTEMPTS {
        let saved = when_free(host, || host.contents())?;
        match when_free(host, || {
            host.replace(&text, State::Numbered(saved.sequence))
        }) {
            Ok(Some(state)) => return Ok((saved.value, state)),
            Ok(None) => {}
            Err(error) => {
                // It may have been emptied before failing.
                give_back(host, &saved.value, State::Numbered(host.sequence()));
                return Err(error);
            }
        }
    }
    Err(failed("the clipboard kept changing"))
}

fn give_back(host: &impl Host, contents: &Contents, state: State) {
    match when_free(host, || host.replace(contents, state)) {
        Ok(Some(_)) => {}
        Ok(None) => tracing::debug!("another app wrote to the clipboard, so it stays as it is"),
        Err(error) => tracing::warn!(%error, "the clipboard was not given back"),
    }
}

fn when_free<T>(
    host: &impl Host,
    mut attempt: impl FnMut() -> Result<T, BoardError>,
) -> Result<T, PlatformError> {
    let deadline = host.now() + BUSY_TIMEOUT;
    loop {
        match attempt() {
            Ok(done) => return Ok(done),
            Err(BoardError::Failed) => return Err(failed("the clipboard could not be used")),
            Err(BoardError::Busy) if host.now() >= deadline => {
                return Err(failed("another app kept the clipboard open"));
            }
            Err(BoardError::Busy) => host.sleep(BUSY_POLL),
        }
    }
}

/// Keys go to whoever is in front, so this runs right before pressing them.
pub(crate) fn in_front(host: &impl Host, target: &Window) -> Result<(), PlatformError> {
    if host.front_window().as_ref() == Some(target) {
        Ok(())
    } else {
        Err(failed("another window came to the front"))
    }
}

fn failed(detail: &str) -> PlatformError {
    PlatformError::Failed {
        detail: detail.to_owned(),
    }
}

struct Copied {
    text: Result<Option<UserText>, PlatformError>,
    /// Of the last write taken for the copy.
    sequence: u32,
}

/// A write after `before` is the copy, if it is seen with the target still in front.
///
/// A key press that failed gets one look and no reading: the app may have copied all the same.
fn wait_for_copy(host: &impl Host, target: &Window, before: u32, pressed: bool) -> Copied {
    let deadline = host.now() + COPY_TIMEOUT;
    let mut sequence = before;
    let text = loop {
        // The number comes first: with the target in front after it, the write was the target's.
        let now = host.sequence();
        if let Err(error) = in_front(host, target) {
            break Err(error);
        }
        if now != before {
            sequence = now;
            // Apps empty the clipboard before writing, so no text yet is not an answer. Neither is a
            // clipboard that is still open: the app is writing.
            if let (
                true,
                Ok(Seen {
                    value,
                    sequence: read,
                }),
            ) = (pressed, host.text())
            {
                sequence = read;
                if let Some(text) = value.filter(|text| !text.is_blank()) {
                    break Ok(Some(text));
                }
            }
        }
        if !pressed || host.now() >= deadline {
            break Ok(None);
        }
        host.sleep(COPY_POLL);
    };
    Copied { text, sequence }
}
