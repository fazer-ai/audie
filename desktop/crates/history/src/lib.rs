//! What the app remembers: the texts it read and the ones it wrote for the user.
//!
//! [`History`] keeps them in SQLite, with the sound of each in a file beside the database. It is one
//! per process, shared by reference between threads, and its calls block on the disk. Whoever adds
//! something says when it happened, so nothing here reads the clock. The sound comes after the entry,
//! through a [`Tape`], because a reading is in the list while it is still being made.
//!
//! [`import`] brings in what audie 0.4.1 and older saved.

mod audio;
mod draft;
mod entry;
mod error;
pub mod import;
mod list;
mod retention;
mod schema;
mod sound;
mod store;
mod tape;
mod timeline;

pub use audio::AudioFile;
pub use draft::SoundDraft;
pub use entry::{Content, Entry, EntryId, Kind, NewDictation, NewReading};
pub use error::HistoryError;
pub use list::{Cursor, EntrySummary, ListQuery, MAX_PAGE, PREVIEW_CHARS, Page};
pub use retention::Retention;
pub use sound::SoundFile;
pub use store::{History, Origin};
pub use tape::Tape;
