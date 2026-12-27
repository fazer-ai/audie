use std::io;

use rusqlite::ErrorCode;

/// Why the history could not do something. No message carries user text: every query binds its
/// values, and SQLite reports the query without them.
#[derive(Debug, thiserror::Error)]
pub enum HistoryError {
    #[error("the history database failed")]
    Database(#[from] rusqlite::Error),
    #[error("the history database could not be brought up to date")]
    Migration(#[from] rusqlite_migration::Error),
    #[error("could not use a file of the history")]
    File(#[from] io::Error),
    #[error("could not serialize the timeline of a reading")]
    Timeline(#[source] serde_json::Error),
}

impl HistoryError {
    /// The stable code the UI looks the sentence up by.
    #[must_use]
    pub fn code(&self) -> &'static str {
        if self.is_disk_full() {
            "disk_full"
        } else if self.is_damaged() {
            "history_damaged"
        } else {
            "history_failed"
        }
    }

    pub(crate) fn is_damaged(&self) -> bool {
        matches!(
            self.sqlite_code(),
            Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)
        )
    }

    fn is_disk_full(&self) -> bool {
        match self {
            Self::File(error) => error.kind() == io::ErrorKind::StorageFull,
            _ => self.sqlite_code() == Some(ErrorCode::DiskFull),
        }
    }

    fn sqlite_code(&self) -> Option<ErrorCode> {
        match self {
            Self::Database(error)
            | Self::Migration(rusqlite_migration::Error::RusqliteError { err: error, .. }) => {
                error.sqlite_error_code()
            }
            _ => None,
        }
    }
}
