use std::sync::Arc;
use std::thread;

use audie_platform::{
    PlatformError, Selection, SelectionReader, SendKey, Surroundings, TextInserter,
};
use audie_user_text::UserText;

use crate::clipboard::Clipboard;
use crate::host::Focus;
use crate::sys::Windows;
use crate::{insertion, selection};

#[derive(Default)]
struct Shared {
    system: Windows,
    clipboard: Clipboard,
}

impl Shared {
    fn settle(&self) {
        self.clipboard.settle(&self.system);
    }
}

/// Reading and typing in other apps. One for the whole app: two would not know about each other's
/// use of the clipboard.
#[derive(Default)]
pub struct WindowsPlatform {
    shared: Arc<Shared>,
}

impl WindowsPlatform {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn selection_reader(&self) -> WindowsSelectionReader {
        WindowsSelectionReader {
            shared: Arc::clone(&self.shared),
        }
    }

    #[must_use]
    pub fn text_inserter(&self) -> WindowsTextInserter {
        WindowsTextInserter {
            shared: Arc::clone(&self.shared),
        }
    }

    /// Gives the clipboard back if a paste still holds it, which takes up to a second. To be called
    /// before the app closes: the user would find the dictation where their copy was.
    pub fn close(&self) {
        self.shared.settle();
    }
}

/// Reads by UI Automation, and by a copy when the app does not answer. Blocks for up to a few
/// seconds with an app that hangs, so it does not belong on the main thread.
///
/// The first question turns accessibility on in Chrome, Edge and Electron apps, and they keep it on.
pub struct WindowsSelectionReader {
    shared: Arc<Shared>,
}

impl SelectionReader for WindowsSelectionReader {
    fn read(&mut self) -> Result<Selection, PlatformError> {
        selection::read(&self.shared.system, &self.shared.clipboard)
    }
}

/// Pastes. The clipboard comes back a second later, in the background. Not for the main thread.
pub struct WindowsTextInserter {
    shared: Arc<Shared>,
}

impl TextInserter for WindowsTextInserter {
    fn insert(&mut self, text: &UserText, then: Option<SendKey>) -> Result<(), PlatformError> {
        insertion::insert(&self.shared.system, &self.shared.clipboard, text, then)?;
        let shared = Arc::clone(&self.shared);
        let restore = thread::Builder::new()
            .name("audie-clipboard".to_owned())
            .spawn(move || shared.settle());
        if restore.is_err() {
            self.shared.settle();
        }
        Ok(())
    }

    fn surroundings(&mut self) -> Option<Surroundings> {
        self.shared.system.surroundings()
    }
}
