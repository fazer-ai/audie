//! Brings in what audie 0.4.1 and older saved.
//!
//! The old files are only read, so going back to the old app finds everything as it was. Nothing in
//! them can stop the app from starting: what cannot be used is left out and reported. A report
//! names fields and counts, and never holds what the user wrote.
//!
//! Both parts can run on every start:
//! - [`OldProfile::settings`] reads and changes nothing. Its result is for an app that has no
//!   settings of its own yet.
//! - [`OldProfile::import_history`] brings each entry once, even one the user deleted since. It
//!   picks up again after an interruption, and after a stay in the old app.

mod history;
mod settings;
mod shortcut;

use std::io;
use std::path::{Path, PathBuf};

pub use history::HistoryImport;
pub use settings::{OldSettings, Skipped, SkippedReason};

use crate::HistoryError;

const SETTINGS: &str = "settings_store.json";
const HISTORY: &str = "history.db";

/// The data folder of the old app (`ai.fazer.reader`).
#[derive(Debug, Clone)]
pub struct OldProfile {
    folder: PathBuf,
}

impl OldProfile {
    /// None when the old app never ran there.
    #[must_use]
    pub fn find(folder: &Path) -> Option<Self> {
        [SETTINGS, HISTORY]
            .iter()
            .any(|name| folder.join(name).is_file())
            .then(|| Self {
                folder: folder.to_owned(),
            })
    }

    fn settings_file(&self) -> PathBuf {
        self.folder.join(SETTINGS)
    }

    fn history_file(&self) -> PathBuf {
        self.folder.join(HISTORY)
    }
}

/// Why a part of the old profile was not imported.
#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("could not read a file of the old app")]
    Unreadable(#[from] io::Error),
    #[error("a file of the old app is damaged")]
    Damaged,
    #[error("could not save what the old app had")]
    History(#[from] HistoryError),
}
