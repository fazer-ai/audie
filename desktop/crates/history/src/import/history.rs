//! `history.db` of the old app: what it read aloud, with the sound and the word times.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use audie_user_text::UserText;
use jiff::Timestamp;
use rusqlite::{Connection, OptionalExtension, Row, params};

use super::{HISTORY, ImportError, OldProfile};
use crate::store::{insert_reading, remove_folder};
use crate::{AudioFile, History, HistoryError, NewReading, timeline};

/// Where the old history is copied to while it is read, in the folder of the new one.
const WORK: &str = "history-import";

/// Where the old app kept the sound files, newest place first.
const AUDIO_FOLDERS: [&str; 2] = ["audio", "recordings"];

/// What came of an import. Entries that came in an earlier one are not counted.
#[derive(Debug, Default)]
pub struct HistoryImport {
    pub imported: u32,
    /// Of the imported ones, how many had lost their sound file or could not have it copied.
    pub without_audio: u32,
    /// Entries left out because they are damaged.
    pub damaged: u32,
    /// Why it ended before the last entry. The next import goes on from there.
    pub stopped: Option<ImportError>,
}

impl OldProfile {
    /// Copies the entries of the old history that were not imported yet, as readings. Not to
    /// be called twice at the same time.
    pub fn import_history(&self, into: &History) -> HistoryImport {
        let mut report = HistoryImport::default();
        report.stopped = self.import(into, &mut report).err();
        report
    }

    fn import(&self, into: &History, report: &mut HistoryImport) -> Result<(), ImportError> {
        let version = match version_of(&self.history_file()) {
            Ok(version) => version,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error.into()),
        };
        let progress = Progress::of(into)?;
        if progress.finished_with.as_ref() == Some(&version) {
            return Ok(());
        }
        let work = into.folder().join(WORK);
        remove_folder(&work)?;
        let result = self
            .copy_history(&work)
            .and_then(|copy| self.import_entries(&copy, progress.last_entry, into, report));
        // It holds the user's text, so it does not stay after a failure either.
        remove_folder(&work)?;
        // A damaged file does not get better: it counts as read until it changes.
        if matches!(result, Ok(()) | Err(ImportError::Damaged)) {
            into.lock()
                .execute(
                    "INSERT INTO old_app_import (id, last_entry, finished_with) VALUES (1, 0, ?1)
                     ON CONFLICT (id) DO UPDATE SET finished_with = excluded.finished_with",
                    [version],
                )
                .map_err(HistoryError::from)?;
        }
        result
    }

    /// Copies the database with its journals. SQLite may have to finish or undo what a crash of the
    /// old app interrupted, and that writes to the file.
    fn copy_history(&self, work: &Path) -> Result<PathBuf, ImportError> {
        fs::create_dir(work)?;
        for suffix in ["-journal", "-wal", ""] {
            let name = format!("{HISTORY}{suffix}");
            match fs::copy(self.folder.join(&name), work.join(&name)) {
                Err(error) if error.kind() == io::ErrorKind::NotFound && !suffix.is_empty() => {}
                copied => {
                    copied?;
                }
            }
        }
        Ok(work.join(HISTORY))
    }

    fn import_entries(
        &self,
        copy: &Path,
        after: i64,
        into: &History,
        report: &mut HistoryImport,
    ) -> Result<(), ImportError> {
        // Every failure to read the copy means the same: it is on a disk that just took it.
        let damaged = |_: rusqlite::Error| ImportError::Damaged;
        let old = Connection::open(copy).map_err(damaged)?;
        if !old
            .table_exists(None, "transcription_history")
            .map_err(damaged)?
        {
            // The old app closed before it ever set its database up.
            return Ok(());
        }
        let mut entries = old
            .prepare(
                "SELECT id, timestamp, saved, transcription_text, file_name
                 FROM transcription_history WHERE id > ?1 ORDER BY id",
            )
            .map_err(damaged)?;
        let mut rows = entries.query([after]).map_err(damaged)?;
        while let Some(row) = rows.next().map_err(damaged)? {
            let id = row.get(0).map_err(damaged)?;
            match OldEntry::read(row) {
                Some(entry) => self.import_entry(id, entry, into, report)?,
                None => {
                    report.damaged += 1;
                    into.write(|transaction| advance(transaction, id))?;
                }
            }
        }
        Ok(())
    }

    fn import_entry(
        &self,
        id: i64,
        entry: OldEntry,
        into: &History,
        report: &mut HistoryImport,
    ) -> Result<(), HistoryError> {
        let sound = self.sound_file(&entry.file_name);
        let audio = match &sound {
            Some(file) => copy_audio(file, into)?,
            None => None,
        };
        let without_audio = audio.is_none();
        let timeline = sound
            .and_then(|file| fs::read(file.with_extension("timeline.json")).ok())
            .and_then(|json| timeline::decode(&json));
        let reading = NewReading {
            at: entry.at,
            text: entry.text,
            // The old history did not keep these.
            source: None,
            voice: None,
            language: None,
            timeline,
            audio,
        };
        // Together, so an entry is never brought twice.
        into.write(|transaction| {
            insert_reading(transaction, reading, entry.favorite)?;
            advance(transaction, id)
        })?;
        report.imported += 1;
        report.without_audio += u32::from(without_audio);
        Ok(())
    }

    /// The sound of an entry, if it is there. Only a plain name counts, so a file made by hand never
    /// reaches outside the folder.
    fn sound_file(&self, name: &str) -> Option<PathBuf> {
        let path = Path::new(name);
        if path.file_name() != Some(OsStr::new(name)) || path.extension() != Some(OsStr::new("wav"))
        {
            return None;
        }
        AUDIO_FOLDERS
            .iter()
            .map(|folder| self.folder.join(folder).join(name))
            .find(|file| file.is_file())
    }
}

struct OldEntry {
    at: Timestamp,
    favorite: bool,
    text: UserText,
    file_name: String,
}

impl OldEntry {
    /// None when a value is missing or of another type.
    fn read(row: &Row<'_>) -> Option<Self> {
        Some(Self {
            at: Timestamp::from_second(row.get(1).ok()?).ok()?,
            favorite: row.get(2).ok()?,
            text: UserText::new(row.get::<_, String>(3).ok()?),
            file_name: row.get(4).ok()?,
        })
    }
}

/// Copies a sound file into the history. None when it cannot be read. A full disk is an error,
/// because the next import can still bring it.
fn copy_audio(from: &Path, into: &History) -> Result<Option<AudioFile>, HistoryError> {
    let to = into.new_audio_file()?;
    match fs::copy(from, to.path()) {
        Ok(_) => Ok(Some(to)),
        Err(error) if error.kind() == io::ErrorKind::StorageFull => Err(error.into()),
        Err(error) => {
            tracing::warn!(%error, "could not copy a sound file of the old app");
            Ok(None)
        }
    }
}

#[derive(Default)]
struct Progress {
    last_entry: i64,
    finished_with: Option<String>,
}

impl Progress {
    fn of(history: &History) -> Result<Self, HistoryError> {
        let progress = history
            .lock()
            .query_row(
                "SELECT last_entry, finished_with FROM old_app_import",
                [],
                |row| {
                    Ok(Self {
                        last_entry: row.get(0)?,
                        finished_with: row.get(1)?,
                    })
                },
            )
            .optional()?;
        Ok(progress.unwrap_or_default())
    }
}

/// Records that the old entry `id` was dealt with.
fn advance(connection: &Connection, id: i64) -> Result<(), HistoryError> {
    connection
        .prepare_cached(
            "INSERT INTO old_app_import (id, last_entry) VALUES (1, ?1)
             ON CONFLICT (id) DO UPDATE SET last_entry = excluded.last_entry",
        )?
        .execute(params![id])?;
    Ok(())
}

/// Tells one state of a file from another without reading it.
fn version_of(file: &Path) -> io::Result<String> {
    let metadata = fs::metadata(file)?;
    let changed = metadata
        .modified()?
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    Ok(format!("{}-{}", metadata.len(), changed.as_nanos()))
}
