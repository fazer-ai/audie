//! What one entry of the history holds.

use std::path::PathBuf;
use std::time::Duration;

use audie_timeline::HistoryTimeline;
use audie_user_text::UserText;
use jiff::Timestamp;
use rusqlite::ToSql;
use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ToSqlOutput, ValueRef};

use crate::AudioFile;

/// Never used again after its entry is deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EntryId(pub i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Reading,
    Dictation,
}

/// A text that was read aloud.
#[derive(Debug)]
pub struct NewReading {
    pub at: Timestamp,
    pub text: UserText,
    /// The app the text came from, by the id the system gives it. Never a window title.
    pub source: Option<String>,
    pub voice: Option<String>,
    /// The main language of the text, by code (`pt-BR`).
    pub language: Option<String>,
    pub timeline: Option<HistoryTimeline>,
    /// From [`History::new_audio_file`](crate::History::new_audio_file), complete.
    pub audio: Option<AudioFile>,
}

/// A text that was dictated.
#[derive(Debug)]
pub struct NewDictation {
    pub at: Timestamp,
    /// What the model heard.
    pub raw: UserText,
    /// What the user got, after the clean-up.
    pub text: UserText,
    pub language: Option<String>,
    /// How long the user spoke.
    pub duration: Duration,
    /// The name of the file it was transcribed from. None when it was spoken to the microphone.
    pub file: Option<String>,
    /// From [`History::new_audio_file`](crate::History::new_audio_file), complete.
    pub audio: Option<AudioFile>,
}

/// One entry, whole. The word timeline of a reading is asked for apart, because it is many times
/// the size of the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: EntryId,
    pub at: Timestamp,
    pub favorite: bool,
    /// The text read, or the final text of a dictation.
    pub text: UserText,
    pub language: Option<String>,
    /// The user can delete the file by hand, so it may be gone.
    pub audio: Option<PathBuf>,
    pub content: Content,
}

/// What only one kind of entry has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    Reading {
        source: Option<String>,
        voice: Option<String>,
    },
    Dictation {
        raw: UserText,
        duration: Duration,
        file: Option<String>,
    },
}

impl Kind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Reading => "reading",
            Self::Dictation => "dictation",
        }
    }
}

impl ToSql for Kind {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(self.as_str().into())
    }
}

impl FromSql for Kind {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        match value.as_str()? {
            "reading" => Ok(Self::Reading),
            "dictation" => Ok(Self::Dictation),
            _ => Err(FromSqlError::InvalidType),
        }
    }
}
