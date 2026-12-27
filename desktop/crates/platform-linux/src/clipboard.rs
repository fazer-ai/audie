//! The clipboard, borrowed: the dictated text goes on it, is pasted, and what the person had goes
//! back.
//!
//! X11 says who wrote last, so every decision is about that. When it is not this app, the person
//! has copied something since, and that stays.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use audie_platform::PlatformError;
use audie_user_text::UserText;

use crate::host::{Board, Chord, Contents, Host, Silence, Which};
use crate::keys;

/// How long pasted text stays. The key press is only queued, and an app that gets to it after the
/// restore pastes the old contents. No signal says it was read: clipboard histories read too.
const PASTE_STAYS: Duration = Duration::from_secs(1);

/// For the desktop to take a copy of what went back. What an app has on the clipboard ends with the
/// app, and until then the last copy taken is the dictation.
const HANDOVER: Duration = Duration::from_millis(300);

/// What has to go back after a paste.
struct Owed {
    borrowed: Vec<(Which, Contents)>,
    due: Instant,
}

/// One transaction at a time. Two at once would each take the other's text for the person's.
#[derive(Default)]
pub(crate) struct Clipboard {
    owed: Mutex<Option<Owed>>,
}

impl Clipboard {
    /// Waits for the last paste to be over and gives the clipboard back.
    pub(crate) fn settle(&self, host: &impl Host) {
        drop(self.settled(host));
    }

    /// The same, for when this app is about to end.
    pub(crate) fn close(&self, host: &impl Host) {
        let _settled = self.settled(host);
        if host.is_ours(Which::Clipboard) {
            host.sleep(HANDOVER);
        }
    }

    fn settled(&self, host: &impl Host) -> MutexGuard<'_, Option<Owed>> {
        let mut slot = self.owed.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(owed) = slot.take() {
            host.sleep(owed.due.saturating_duration_since(host.now()));
            give_back(host, &owed.borrowed);
        }
        slot
    }

    /// Pastes `text`, if it is still `ready` when the keys go, which can be a while after the call.
    /// What the clipboard had goes back on the next [`Self::settle`].
    pub(crate) fn paste(
        &self,
        host: &impl Host,
        chord: Chord,
        text: &UserText,
        ready: impl FnOnce() -> Result<(), PlatformError>,
    ) -> Result<(), PlatformError> {
        let mut slot = self.settled(host);
        keys::wait_for_release(host);
        let mut borrowed = Vec::new();
        for which in selections_of(chord) {
            borrowed.push((*which, host.contents(*which).map_err(unreadable)?));
        }
        let pasted = selections_of(chord)
            .iter()
            .try_for_each(|which| host.write_passing(*which, text).map_err(unwritable))
            .and_then(|()| ready())
            .and_then(|()| host.press(chord));
        if pasted.is_ok() {
            *slot = Some(Owed {
                borrowed,
                due: host.now() + PASTE_STAYS,
            });
        } else {
            give_back(host, &borrowed);
        }
        pasted
    }
}

/// Where an app looks for the text. Shift+Insert reads the clipboard in most apps and the primary
/// selection in terminals. A text field that loses the primary selection also loses the selected
/// text the dictation should replace, so it is left alone whenever the clipboard is enough.
fn selections_of(chord: Chord) -> &'static [Which] {
    match chord {
        Chord::CtrlV | Chord::CtrlShiftV => &[Which::Clipboard],
        Chord::ShiftInsert => &[Which::Clipboard, Which::Primary],
        Chord::Enter | Chord::CtrlEnter => &[],
    }
}

fn give_back(host: &impl Board, borrowed: &[(Which, Contents)]) {
    for (which, contents) in borrowed {
        if !host.is_ours(*which) {
            tracing::debug!(?which, "another app wrote there, so it stays as it is");
        } else if let Err(silence) = host.replace(*which, contents) {
            tracing::warn!(?which, ?silence, "what was there did not go back");
        }
    }
}

fn unreadable(silence: Silence) -> PlatformError {
    PlatformError::Failed {
        detail: format!("the clipboard could not be saved: {silence:?}"),
    }
}

fn unwritable(silence: Silence) -> PlatformError {
    PlatformError::Failed {
        detail: format!("the clipboard could not be written: {silence:?}"),
    }
}
