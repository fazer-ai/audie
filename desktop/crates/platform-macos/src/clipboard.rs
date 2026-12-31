//! The clipboard, borrowed: whatever goes on it comes off, and what the user had goes back.
//!
//! Who wrote last is told by the change count alone, so every decision is about it. When it moved
//! in a way that was not expected, somebody else wrote. Then the clipboard is neither read nor
//! restored: losing the old contents is bad, but reading text the user never selected, or writing
//! over what they have just copied, is worse.

use std::sync::{Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::{Duration, Instant};

use audie_platform::PlatformError;
use audie_user_text::UserText;

use crate::access;
use crate::host::{App, Contents, Host, Letter};
use crate::keys;

/// A copy that lands after this is not read, and stays in the place of what the user had: from then on
/// it looks the same as a copy of their own, so nothing is put back over it.
const COPY_TIMEOUT: Duration = Duration::from_secs(1);
const COPY_POLL: Duration = Duration::from_millis(10);

/// Writes this soon after the first one, or after the key press, are all the copy. Claude Code writes its selection twice, by
/// the terminal and by `pbcopy`, and nobody copies something else by hand that fast.
const COPY_BURST: Duration = Duration::from_millis(250);

/// How long pasted text stays. The key press is only queued, and an app that gets to it after the
/// restore pastes the old contents. No signal says it was read: clipboard histories read too.
const PASTE_STAYS: Duration = Duration::from_secs(1);

const SNAPSHOT_ATTEMPTS: usize = 3;

/// What has to go back after a paste or a copy.
struct Owed {
    contents: Contents,
    /// The count our own write left. Any other means the clipboard is no longer ours.
    count: isize,
    due: Instant,
    /// The text of a copy, which the app may write once more before `due`.
    copied: Option<UserText>,
}

/// One transaction at a time. Two at once would each take the other's text for the user's.
#[derive(Default)]
pub(crate) struct Clipboard {
    owed: Mutex<Option<Owed>>,
}

impl Clipboard {
    /// Waits for the last paste or copy to be over and gives the clipboard back.
    pub(crate) fn settle(&self, host: &impl Host) {
        drop(self.settled(host));
    }

    pub(crate) fn owes(&self) -> bool {
        match self.owed.try_lock() {
            Ok(slot) => slot.is_some(),
            Err(TryLockError::Poisoned(slot)) => slot.into_inner().is_some(),
            // Whoever holds it is giving it back, or about to.
            Err(TryLockError::WouldBlock) => false,
        }
    }

    fn settled(&self, host: &impl Host) -> MutexGuard<'_, Option<Owed>> {
        let mut slot = self.owed.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(owed) = slot.take() {
            host.sleep(owed.due.saturating_duration_since(host.now()));
            let count = host.change_count();
            let written_again =
                count != owed.count && owed.copied.is_some() && host.text() == owed.copied;
            let ours = if written_again { count } else { owed.count };
            give_back(host, &owed.contents, ours);
        }
        slot
    }

    /// Copies what is selected in `target`. `None` when it copied no text. After a text, what the
    /// clipboard had goes back on the next [`Self::settle`].
    pub(crate) fn copy_from(
        &self,
        host: &impl Host,
        target: &App,
    ) -> Result<Option<UserText>, PlatformError> {
        let mut slot = self.settled(host);
        keys::wait_for_release(host);
        in_front(host, target)?;
        let (contents, before) = snapshot(host)?;
        // Reading a large clipboard takes time, and the user may have moved to another app.
        in_front(host, target)?;
        let pressed_at = host.now();
        let pressed = keys::press(host, Letter::C);
        let copied = wait_for_copy(host, target, before, pressed_at, pressed.is_ok());
        // Not before the time of a second write, which would land on top of what goes back.
        if let Some(Landed { count, at }) = copied.landed {
            *slot = Some(Owed {
                contents,
                count,
                due: at + COPY_BURST,
                copied: copied.text.as_ref().ok().cloned().flatten(),
            });
        }
        pressed.and(copied.text)
    }

    /// Pastes `text` in `target`. What the clipboard had goes back on the next [`Self::settle`].
    pub(crate) fn paste_into(
        &self,
        host: &impl Host,
        target: &App,
        text: &UserText,
    ) -> Result<(), PlatformError> {
        let mut slot = self.settled(host);
        keys::wait_for_release(host);
        in_front(host, target)?;
        let (contents, _) = snapshot(host)?;
        host.write_passing(text);
        let count = host.change_count();
        let pasted = in_front(host, target).and_then(|()| keys::press(host, Letter::V));
        if pasted.is_ok() {
            *slot = Some(Owed {
                contents,
                count,
                due: host.now() + PASTE_STAYS,
                copied: None,
            });
        } else {
            give_back(host, &contents, count);
        }
        pasted
    }
}

/// Everything on the clipboard and the count it had.
fn snapshot(host: &impl Host) -> Result<(Contents, isize), PlatformError> {
    for _ in 0..SNAPSHOT_ATTEMPTS {
        let count = host.change_count();
        let contents = host.contents().map_err(|_| PlatformError::Failed {
            detail: "the system does not let the clipboard be read".to_owned(),
        })?;
        if host.change_count() == count {
            return Ok((contents, count));
        }
    }
    Err(PlatformError::Failed {
        detail: "the clipboard kept changing".to_owned(),
    })
}

fn give_back(host: &impl Host, contents: &Contents, ours: isize) {
    if host.change_count() == ours {
        host.replace(contents);
    } else {
        tracing::debug!("another app wrote to the clipboard, so it stays as it is");
    }
}

/// Keys go to whoever is in front, so this runs right before pressing them.
pub(crate) fn in_front(host: &impl Host, target: &App) -> Result<(), PlatformError> {
    if host.front_app().as_ref() != Some(target) {
        return Err(moved());
    }
    if !access::covers(host, target) {
        return Err(PlatformError::NotAllowed);
    }
    Ok(())
}

fn moved() -> PlatformError {
    PlatformError::Failed {
        detail: "another app came to the front".to_owned(),
    }
}

struct Copied {
    text: Result<Option<UserText>, PlatformError>,
    /// The copy, when it is on the clipboard.
    landed: Option<Landed>,
}

#[derive(Clone, Copy)]
struct Landed {
    /// The count of its last write.
    count: isize,
    /// When its first write was seen.
    at: Instant,
}

/// The copy is the write right after `before`, or all of them within [`COPY_BURST`], seen with the target
/// still in front.
///
/// A key press that failed gets one look and no reading: the app may have copied all the same.
fn wait_for_copy(
    host: &impl Host,
    target: &App,
    before: isize,
    pressed_at: Instant,
    pressed: bool,
) -> Copied {
    let deadline = host.now() + COPY_TIMEOUT;
    let mut landed: Option<Landed> = None;
    let text = loop {
        // The count comes first: with the target in front after it, the write was the target's.
        let count = host.change_count();
        if host.front_app().as_ref() != Some(target) {
            break Err(moved());
        }
        if count != landed.map_or(before, |landed| landed.count) {
            let now = host.now();
            let first = landed.map_or(pressed_at, |landed| landed.at);
            let is_copy =
                now < first + COPY_BURST || (landed.is_none() && count == before.wrapping_add(1));
            if is_copy {
                let at = landed.map_or(now, |landed| landed.at);
                landed = Some(Landed { count, at });
            } else {
                break Err(PlatformError::Failed {
                    detail: "another app wrote to the clipboard".to_owned(),
                });
            }
        }
        if pressed && landed.is_some() {
            // Apps empty the clipboard before writing, so no text yet is not an answer.
            let text = host.text().filter(|text| !text.is_blank());
            if text.is_some() && Some(host.change_count()) == landed.map(|landed| landed.count) {
                break Ok(text);
            }
        }
        if !pressed || host.now() >= deadline {
            break Ok(None);
        }
        host.sleep(COPY_POLL);
    };
    Copied { text, landed }
}
