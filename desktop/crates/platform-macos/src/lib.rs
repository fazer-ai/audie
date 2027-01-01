//! `audie-platform` for macOS: the selection, typing text and the permissions.
//!
//! [`MacPlatform`] hands out the reader and the inserter, which share one clipboard. Everything
//! that decides is written against the traits in `host`, and the calls to the system are in `sys`.
//!
//! The app has to be running its main run loop: the front app and the keyboard layout come from it.
#![cfg(target_os = "macos")]

mod access;
mod clipboard;
mod crop;
mod focus;
mod host;
mod insertion;
mod keys;
mod permissions;
mod screen;
mod selection;
mod sys;
#[cfg(test)]
mod tests;
mod words;

use std::sync::Arc;
use std::thread;

use audie_platform::{
    PlatformError, Selection, SelectionReader, SendKey, Surroundings, TextInserter,
};
use audie_user_text::UserText;

use clipboard::Clipboard;
pub use permissions::MacPermissions;
pub use screen::MacScreenReader;
use sys::Mac;

/// The person asked the system for less movement.
#[must_use]
pub fn reduced_motion() -> bool {
    sys::settings::reduced_motion()
}

/// This is the version for Intel, running on a Mac with an Apple chip.
#[must_use]
pub fn is_intel_on_apple() -> bool {
    sys::settings::is_translated()
}

/// Reading and typing in other apps. One for the whole app: two would not know about each other's
/// use of the clipboard.
#[derive(Default)]
pub struct MacPlatform {
    clipboard: Arc<Clipboard>,
}

impl MacPlatform {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn selection_reader(&self) -> MacSelectionReader {
        MacSelectionReader {
            clipboard: Arc::clone(&self.clipboard),
        }
    }

    #[must_use]
    pub fn text_inserter(&self) -> MacTextInserter {
        MacTextInserter {
            clipboard: Arc::clone(&self.clipboard),
        }
    }

    /// Gives the clipboard back if a paste or a copy still holds it, which takes up to a second. To be called
    /// before the app closes: the user would find the dictation where their copy was.
    pub fn close(&self) {
        self.clipboard.settle(&Mac);
    }
}

/// Reads by accessibility, and by a copy when the app does not answer. Blocks for up to a few
/// seconds with an app that hangs, so it does not belong on the main thread.
pub struct MacSelectionReader {
    clipboard: Arc<Clipboard>,
}

impl SelectionReader for MacSelectionReader {
    fn read(&mut self) -> Result<Selection, PlatformError> {
        let read = selection::read(&Mac, &self.clipboard);
        settle_soon(&self.clipboard);
        read
    }
}

/// Gives the clipboard back in the background, when a paste or a copy still holds it.
fn settle_soon(clipboard: &Arc<Clipboard>) {
    if !clipboard.owes() {
        return;
    }
    let waiting = Arc::clone(clipboard);
    let restore = thread::Builder::new()
        .name("audie-clipboard".to_owned())
        .spawn(move || waiting.settle(&Mac));
    if restore.is_err() {
        clipboard.settle(&Mac);
    }
}

/// Pastes. The clipboard comes back a second later, in the background. Not for the main thread.
pub struct MacTextInserter {
    clipboard: Arc<Clipboard>,
}

impl TextInserter for MacTextInserter {
    fn insert(&mut self, text: &UserText, then: Option<SendKey>) -> Result<(), PlatformError> {
        insertion::insert(&Mac, &self.clipboard, text, then)?;
        settle_soon(&self.clipboard);
        Ok(())
    }

    fn surroundings(&mut self) -> Option<Surroundings> {
        focus::surroundings(&Mac)
    }
}
