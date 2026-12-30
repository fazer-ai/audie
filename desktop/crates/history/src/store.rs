//! The history itself: opening it, and one entry at a time.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use audie_timeline::HistoryTimeline;
use audie_user_text::UserText;
use jiff::Timestamp;
use rusqlite::{Connection, OptionalExtension, Params, Row, Transaction, params};

use crate::audio::AudioFolder;
use crate::{
    AudioFile, Content, Entry, EntryId, HistoryError, Kind, NewDictation, NewReading, schema,
    timeline,
};

// None of these is a name the old app uses, because both may live in the same folder.
const DATABASE: &str = "history.sqlite3";
const AUDIO: &str = "history-audio";
const DAMAGED: &str = "history-damaged";

/// Where the history in use came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    New,
    File,
    /// The file was damaged. It was moved aside, with its sound files, and the history is empty.
    Reset,
}

pub struct History {
    folder: PathBuf,
    origin: Origin,
    audio: AudioFolder,
    connection: Mutex<Connection>,
}

impl History {
    /// Opens the history kept in `folder`, or starts it. Only one may be open for a folder at a
    /// time: opening deletes the sound files no entry has, which is what a crash leaves.
    pub fn open(folder: &Path) -> Result<Self, HistoryError> {
        fs::create_dir_all(folder)?;
        let path = folder.join(DATABASE);
        let found = if path.exists() {
            Origin::File
        } else {
            Origin::New
        };
        let ((connection, audio_names), origin) = match connect(&path) {
            Ok(connected) => (connected, found),
            Err(error) if error.is_damaged() => {
                tracing::error!(%error, "the history is damaged, starting a new one");
                set_aside(folder)?;
                (connect(&path)?, Origin::Reset)
            }
            Err(error) => return Err(error),
        };
        let audio = AudioFolder::open(folder.join(AUDIO))?;
        audio.sweep(&audio_names)?;
        Ok(Self {
            folder: folder.to_owned(),
            origin,
            audio,
            connection: Mutex::new(connection),
        })
    }

    #[must_use]
    pub fn origin(&self) -> Origin {
        self.origin
    }

    /// A WAV file to write the sound of the next entry to.
    pub fn new_audio_file(&self) -> Result<AudioFile, HistoryError> {
        Ok(self.audio.new_file()?)
    }

    pub fn add_reading(&self, reading: NewReading) -> Result<EntryId, HistoryError> {
        self.write(|transaction| insert_reading(transaction, reading, false))
    }

    pub fn add_dictation(&self, dictation: NewDictation) -> Result<EntryId, HistoryError> {
        self.write(|transaction| {
            transaction.execute(
                "INSERT INTO entry (kind, at, text, language, raw_text, duration_ms, audio_file, source)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    Kind::Dictation,
                    dictation.at.as_millisecond(),
                    dictation.text.expose(),
                    dictation.language,
                    dictation.raw.expose(),
                    millis(dictation.duration),
                    dictation.audio.as_ref().and_then(AudioFile::name),
                    dictation.file,
                ],
            )?;
            let id = EntryId(transaction.last_insert_rowid());
            dictation.audio.map(AudioFile::keep).transpose()?;
            Ok(id)
        })
    }

    /// Gives an entry its sound, and the word timeline of a reading. Returns whether the entry was
    /// still there. When it was not, the file goes away.
    pub(crate) fn attach_sound(
        &self,
        id: EntryId,
        audio: AudioFile,
        timeline: Option<&HistoryTimeline>,
    ) -> Result<bool, HistoryError> {
        self.write(|transaction| {
            let changed = transaction.execute(
                "UPDATE entry SET audio_file = ?2 WHERE id = ?1 AND audio_file IS NULL",
                params![id.0, audio.name()],
            )?;
            if changed == 0 {
                return Ok(false);
            }
            if let Some(timeline) = timeline {
                insert_timeline(transaction, id, timeline)?;
            }
            audio.keep()?;
            Ok(true)
        })
    }

    pub fn get(&self, id: EntryId) -> Result<Option<Entry>, HistoryError> {
        let entry = self
            .lock()
            .prepare_cached(
                "SELECT id, at, favorite, text, language, audio_file, kind, source, voice, raw_text,
                        duration_ms
                 FROM entry WHERE id = ?1",
            )?
            .query_row([id.0], |row| self.entry(row))
            .optional()?;
        Ok(entry)
    }

    /// The word timeline of a reading. None when it was saved without one, or by a newer version of
    /// the app in a shape this one does not know.
    pub fn timeline(&self, id: EntryId) -> Result<Option<HistoryTimeline>, HistoryError> {
        let json: Option<String> = self
            .lock()
            .prepare_cached("SELECT json FROM timeline WHERE entry_id = ?1")?
            .query_row([id.0], |row| row.get(0))
            .optional()?;
        Ok(json.and_then(|json| timeline::decode(json.as_bytes())))
    }

    /// Returns whether the entry was there.
    pub fn set_favorite(&self, id: EntryId, favorite: bool) -> Result<bool, HistoryError> {
        let changed = self.lock().execute(
            "UPDATE entry SET favorite = ?2 WHERE id = ?1",
            params![id.0, favorite],
        )?;
        Ok(changed > 0)
    }

    /// Deletes an entry and its sound file. Returns whether it was there.
    pub fn delete(&self, id: EntryId) -> Result<bool, HistoryError> {
        Ok(self.delete_where("id = ?1", [id.0])? > 0)
    }

    /// Deletes everything, favorites included, and what was set aside from a damaged history. What
    /// was imported from the old app does not come back.
    pub fn delete_all(&self) -> Result<(), HistoryError> {
        let files = self.write(|transaction| {
            // Erasing the words of tens of thousands of entries from the index, one after the other,
            // takes half a minute. The index is emptied at once instead.
            transaction.execute_batch(
                "INSERT INTO entry_search (entry_search, rank) VALUES ('secure-delete', 0)",
            )?;
            let files = delete_rows(transaction, "true", [])?;
            transaction.execute_batch(
                "INSERT INTO entry_search (entry_search) VALUES ('delete-all');
                 INSERT INTO entry_search (entry_search, rank) VALUES ('secure-delete', 1);",
            )?;
            Ok(files)
        })?;
        self.remove_audio(&files);
        self.lock().execute_batch("VACUUM")?;
        self.forget_deleted()?;
        remove_folder(&self.folder.join(DAMAGED))?;
        Ok(())
    }

    /// Deletes the entries `condition` picks, with their files. `condition` is never made of input.
    pub(crate) fn delete_where(
        &self,
        condition: &str,
        values: impl Params,
    ) -> Result<usize, HistoryError> {
        let files = delete_rows(&self.lock(), condition, values)?;
        if !files.is_empty() {
            self.remove_audio(&files);
            self.forget_deleted()?;
        }
        Ok(files.len())
    }

    /// Runs after the entries are gone: a crash in between leaves files without an entry, which the
    /// next start deletes.
    fn remove_audio(&self, files: &[Option<String>]) {
        for name in files.iter().flatten() {
            self.audio.remove(name);
        }
    }

    /// Empties the write-ahead log, where pages from before a delete still have the text.
    fn forget_deleted(&self) -> Result<(), HistoryError> {
        self.lock()
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
        Ok(())
    }

    /// Runs `work` in a transaction, undone whole when it fails.
    pub(crate) fn write<T>(
        &self,
        work: impl FnOnce(&Transaction<'_>) -> Result<T, HistoryError>,
    ) -> Result<T, HistoryError> {
        let mut connection = self.lock();
        let transaction = connection.transaction()?;
        let done = work(&transaction)?;
        transaction.commit()?;
        Ok(done)
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, Connection> {
        // A transaction a panic cut short was rolled back when it was dropped.
        self.connection
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn folder(&self) -> &Path {
        &self.folder
    }

    fn entry(&self, row: &Row<'_>) -> rusqlite::Result<Entry> {
        let audio: Option<String> = row.get("audio_file")?;
        let content = match row.get("kind")? {
            Kind::Reading => Content::Reading {
                source: row.get("source")?,
                voice: row.get("voice")?,
            },
            Kind::Dictation => Content::Dictation {
                raw: UserText::new(row.get::<_, String>("raw_text")?),
                duration: Duration::from_millis(row.get::<_, i64>("duration_ms")?.unsigned_abs()),
                file: row.get("source")?,
            },
        };
        Ok(Entry {
            id: EntryId(row.get("id")?),
            at: timestamp(row, 1)?,
            favorite: row.get("favorite")?,
            text: UserText::new(row.get::<_, String>("text")?),
            language: row.get("language")?,
            audio: audio.map(|name| self.audio.path_of(&name)),
            content,
        })
    }
}

/// Deletes the entries `condition` picks. Returns the sound file each one had.
fn delete_rows(
    connection: &Connection,
    condition: &str,
    values: impl Params,
) -> Result<Vec<Option<String>>, HistoryError> {
    let files = connection
        .prepare_cached(&format!(
            "DELETE FROM entry WHERE {condition} RETURNING audio_file"
        ))?
        .query_map(values, |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    Ok(files)
}

pub(crate) fn insert_reading(
    transaction: &Transaction<'_>,
    reading: NewReading,
    favorite: bool,
) -> Result<EntryId, HistoryError> {
    transaction.execute(
        "INSERT INTO entry (kind, at, favorite, text, language, source, voice, audio_file)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            Kind::Reading,
            reading.at.as_millisecond(),
            favorite,
            reading.text.expose(),
            reading.language,
            reading.source,
            reading.voice,
            reading.audio.as_ref().and_then(AudioFile::name),
        ],
    )?;
    let id = EntryId(transaction.last_insert_rowid());
    if let Some(timeline) = &reading.timeline {
        insert_timeline(transaction, id, timeline)?;
    }
    reading.audio.map(AudioFile::keep).transpose()?;
    Ok(id)
}

fn insert_timeline(
    transaction: &Transaction<'_>,
    id: EntryId,
    timeline: &HistoryTimeline,
) -> Result<(), HistoryError> {
    transaction.execute(
        "INSERT INTO timeline (entry_id, json) VALUES (?1, ?2)",
        params![id.0, timeline::encode(timeline)?],
    )?;
    Ok(())
}

pub(crate) fn timestamp(row: &Row<'_>, column: usize) -> rusqlite::Result<Timestamp> {
    let millis: i64 = row.get(column)?;
    Timestamp::from_millisecond(millis)
        .map_err(|_| rusqlite::Error::IntegralValueOutOfRange(column, millis))
}

pub(crate) fn millis(duration: Duration) -> i64 {
    i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
}

/// Deletes a folder that may not be there.
pub(crate) fn remove_folder(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Opens the database and reads the names of the sound files in use.
fn connect(path: &Path) -> Result<(Connection, HashSet<String>), HistoryError> {
    let connection = schema::open(path)?;
    let names = connection
        .prepare("SELECT audio_file FROM entry WHERE audio_file IS NOT NULL")?
        .query_map([], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    Ok((connection, names))
}

/// Moves a damaged history out of the way, over the one set aside before.
fn set_aside(folder: &Path) -> io::Result<()> {
    let aside = folder.join(DAMAGED);
    remove_folder(&aside)?;
    fs::create_dir(&aside)?;
    let companions = ["-wal", "-shm"].map(|suffix| format!("{DATABASE}{suffix}"));
    for name in companions
        .iter()
        .map(String::as_str)
        .chain([AUDIO, DATABASE])
    {
        match fs::rename(folder.join(name), aside.join(name)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    Ok(())
}
