use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use audie_history::History;
use audie_history::import::{HistoryImport, ImportError, OldProfile};
use rusqlite::{Connection, params};
use tempfile::TempDir;

use crate::support::{Fixture, at, reading, texts};

const TIMELINE: &str = r#"{"version":1,"display_text":"um","sample_rate":24000,"chunks":[]}"#;

/// The history of the old app, made with its own schema.
struct OldApp {
    folder: TempDir,
}

impl OldApp {
    fn new() -> Self {
        let old = Self {
            folder: tempfile::tempdir().unwrap(),
        };
        fs::create_dir(old.path().join("audio")).unwrap();
        old.database()
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS transcription_history (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    file_name TEXT NOT NULL,
                    timestamp INTEGER NOT NULL,
                    saved BOOLEAN NOT NULL DEFAULT 0,
                    title TEXT NOT NULL,
                    transcription_text TEXT NOT NULL
                );
                PRAGMA user_version = 1;",
            )
            .unwrap();
        old
    }

    fn path(&self) -> &Path {
        self.folder.path()
    }

    fn database(&self) -> Connection {
        Connection::open(self.path().join("history.db")).unwrap()
    }

    /// Adds an entry with its files. Its name is its text, and its time grows with it.
    fn read(&self, seconds: i64, text: &str) {
        self.insert(&format!("{text}.wav"), seconds, text);
        fs::write(self.audio(text, "wav"), text).unwrap();
        fs::write(self.audio(text, "timeline.json"), TIMELINE).unwrap();
    }

    fn insert(&self, file_name: &str, seconds: i64, text: &str) {
        self.database()
            .execute(
                "INSERT INTO transcription_history
                     (file_name, timestamp, saved, title, transcription_text)
                 VALUES (?1, ?2, 0, 'a date', ?3)",
                params![file_name, at(seconds).as_second(), text],
            )
            .unwrap();
        self.touch();
    }

    fn execute(&self, sql: &str) {
        self.database().execute_batch(sql).unwrap();
        self.touch();
    }

    /// Two writes of a test can fall in the same instant of the file system.
    fn touch(&self) {
        let file = fs::File::options()
            .write(true)
            .open(self.path().join("history.db"))
            .unwrap();
        let changed = file.metadata().unwrap().modified().unwrap();
        file.set_modified(changed.max(SystemTime::UNIX_EPOCH) + Duration::from_secs(1))
            .unwrap();
    }

    fn audio(&self, stem: &str, extension: &str) -> PathBuf {
        self.path()
            .join("audio")
            .join(format!("{stem}.{extension}"))
    }

    fn import(&self, into: &History) -> HistoryImport {
        OldProfile::find(self.path()).unwrap().import_history(into)
    }

    /// Every file with its content and the time it was changed.
    fn snapshot(&self) -> BTreeMap<PathBuf, (Vec<u8>, SystemTime)> {
        [self.path().to_owned(), self.path().join("audio")]
            .iter()
            .flat_map(|folder| fs::read_dir(folder).unwrap())
            .map(|file| file.unwrap().path())
            .filter(|path| path.is_file())
            .map(|path| {
                let changed = fs::metadata(&path).unwrap().modified().unwrap();
                (path.clone(), (fs::read(&path).unwrap(), changed))
            })
            .collect()
    }
}

/// Imported, without audio, damaged. Asserts that it went to the end.
fn counts(report: &HistoryImport) -> (u32, u32, u32) {
    assert!(report.stopped.is_none(), "{:?}", report.stopped);
    (report.imported, report.without_audio, report.damaged)
}

#[test]
fn an_entry_comes_with_its_sound_its_words_and_its_star() {
    let old = OldApp::new();
    old.read(1, "um");
    old.read(2, "dois");
    old.execute("UPDATE transcription_history SET saved = 1 WHERE id = 1");
    let before = old.snapshot();

    let new = Fixture::new();
    assert_eq!(counts(&old.import(&new.history)), (2, 0, 0));

    let page = new.history.list(&Default::default(), 10).unwrap();
    let id = page.entries[1].id;
    let entry = new.history.get(id).unwrap().unwrap();
    assert_eq!(entry.text.expose(), "um");
    assert_eq!(entry.at, at(1));
    assert!(entry.favorite);
    assert_eq!(fs::read(entry.audio.unwrap()).unwrap(), b"um");
    let timeline = new.history.timeline(id).unwrap().unwrap();
    assert_eq!(timeline.display_text, "um");

    assert_eq!(old.snapshot(), before);
    assert!(!new.path().join("history-import").exists());
}

#[test]
fn the_new_history_can_live_in_the_folder_of_the_old_app() {
    let old = OldApp::new();
    old.read(1, "um");
    let before = old.snapshot();
    let history = History::open(old.path()).unwrap();
    assert_eq!(counts(&old.import(&history)), (1, 0, 0));
    history.delete_all().unwrap();
    drop(history);
    History::open(old.path()).unwrap();

    let after = old.snapshot();
    for (path, file) in before {
        assert_eq!(after.get(&path), Some(&file), "{}", path.display());
    }
}

#[test]
fn an_entry_comes_once_even_after_it_was_deleted() {
    let old = OldApp::new();
    old.read(1, "um");
    let new = Fixture::new();
    old.import(&new.history);
    new.history.delete_all().unwrap();

    let new = new.restart();
    assert_eq!(counts(&old.import(&new.history)), (0, 0, 0));
    // With the old file changed, so the entries are read again.
    old.touch();
    assert_eq!(counts(&old.import(&new.history)), (0, 0, 0));
    assert!(texts(&new.history).is_empty());
}

#[test]
fn what_was_read_in_a_stay_in_the_old_app_comes_later() {
    let old = OldApp::new();
    old.read(1, "um");
    let new = Fixture::new();
    old.import(&new.history);
    new.history.add_reading(reading(2, "aqui")).unwrap();
    old.read(3, "dois");
    assert_eq!(counts(&old.import(&new.history)), (1, 0, 0));
    assert_eq!(texts(&new.history), ["dois", "aqui", "um"]);
}

#[test]
fn an_interrupted_import_goes_on_from_where_it_stopped() {
    let old = OldApp::new();
    old.read(1, "um");
    old.read(2, "dois");
    old.read(3, "tres");
    let new = Fixture::new();
    // The history refuses one entry, as a full disk would.
    let trouble = Connection::open(new.path().join("history.sqlite3")).unwrap();
    trouble
        .execute_batch(
            "CREATE TRIGGER trouble BEFORE INSERT ON entry WHEN new.text = 'dois'
             BEGIN SELECT RAISE(ABORT, 'full'); END;",
        )
        .unwrap();
    let report = old.import(&new.history);
    assert_eq!(report.imported, 1);
    assert!(matches!(report.stopped, Some(ImportError::History(_))));
    assert_eq!(new.audio_files().len(), 1);

    trouble.execute_batch("DROP TRIGGER trouble").unwrap();
    assert_eq!(counts(&old.import(&new.history)), (2, 0, 0));
    assert_eq!(texts(&new.history), ["tres", "dois", "um"]);
}

#[test]
fn a_lost_sound_or_timeline_costs_only_itself() {
    let old = OldApp::new();
    old.read(1, "um");
    old.read(2, "dois");
    fs::remove_file(old.audio("um", "wav")).unwrap();
    fs::write(old.audio("dois", "timeline.json"), b"{\"version\":1,").unwrap();
    let new = Fixture::new();
    assert_eq!(counts(&old.import(&new.history)), (2, 1, 0));

    let page = new.history.list(&Default::default(), 10).unwrap();
    let has_audio: Vec<_> = page.entries.iter().map(|entry| entry.has_audio).collect();
    assert_eq!(has_audio, [true, false]);
    assert_eq!(new.history.timeline(page.entries[0].id).unwrap(), None);
}

#[test]
fn the_sound_folder_of_the_first_versions_counts() {
    let old = OldApp::new();
    old.read(1, "um");
    fs::rename(old.path().join("audio"), old.path().join("recordings")).unwrap();
    let new = Fixture::new();
    assert_eq!(counts(&old.import(&new.history)), (1, 0, 0));
}

#[test]
fn a_name_that_leaves_the_folder_is_not_followed() {
    let old = OldApp::new();
    fs::write(old.path().join("outside.wav"), b"private").unwrap();
    fs::write(old.path().join("audio/notes.txt"), b"private").unwrap();
    let absolute = old.path().join("outside.wav");
    for name in [
        "../outside.wav",
        absolute.to_str().unwrap(),
        "notes.txt",
        "",
    ] {
        old.insert(name, 1, "x");
    }
    let new = Fixture::new();
    assert_eq!(counts(&old.import(&new.history)), (4, 4, 0));
    assert!(new.audio_files().is_empty());
}

#[test]
fn a_damaged_entry_is_counted_and_the_others_come() {
    let old = OldApp::new();
    old.read(1, "um");
    old.execute(
        "INSERT INTO transcription_history (file_name, timestamp, title, transcription_text)
         VALUES ('a.wav', 'yesterday', '', 'x'), ('b.wav', 9e18, '', 'x'), ('c.wav', 1, '', x'ff');",
    );
    old.read(2, "dois");
    let new = Fixture::new();
    assert_eq!(counts(&old.import(&new.history)), (2, 0, 3));
    old.touch();
    assert_eq!(counts(&old.import(&new.history)), (0, 0, 0));
}

#[test]
fn a_damaged_database_does_not_get_in_the_way() {
    let old = OldApp::new();
    fs::write(old.path().join("history.db"), vec![7; 4096]).unwrap();
    let new = Fixture::new();
    let report = old.import(&new.history);
    assert!(matches!(report.stopped, Some(ImportError::Damaged)));
    assert!(!new.path().join("history-import").exists());
    new.history.add_reading(reading(1, "aqui")).unwrap();
    // It is not read again while it is the same.
    assert_eq!(counts(&old.import(&new.history)), (0, 0, 0));
}

#[test]
fn the_entries_before_the_damage_come() {
    let old = OldApp::new();
    let long = "palavra ".repeat(200);
    for n in 0..200 {
        old.insert("", n, &long);
    }
    let file = old.path().join("history.db");
    let mut bytes = fs::read(&file).unwrap();
    let half = bytes.len() / 2;
    bytes[half..].fill(7);
    fs::write(&file, bytes).unwrap();

    let new = Fixture::new();
    let report = old.import(&new.history);
    assert!(matches!(report.stopped, Some(ImportError::Damaged)));
    assert!((1..200).contains(&report.imported), "{}", report.imported);
}

/// The old app died in the middle of a write: its database is only right with its journal.
#[test]
fn a_write_the_old_app_did_not_finish_is_undone_in_the_copy() {
    let old = OldApp::new();
    let before_the_write = "antes ".repeat(20);
    for n in 0..200 {
        old.insert("", n, &before_the_write);
    }
    let crashed = OldApp::new();
    let writing = old.database();
    // A cache of one page, so the change reaches the file before the commit.
    writing
        .execute_batch(
            "PRAGMA cache_size = 1; BEGIN IMMEDIATE;
             UPDATE transcription_history SET transcription_text = 'depois';",
        )
        .unwrap();
    for name in ["history.db", "history.db-journal"] {
        fs::copy(old.path().join(name), crashed.path().join(name)).unwrap();
    }
    let before = crashed.snapshot();
    let new = Fixture::new();
    assert_eq!(counts(&crashed.import(&new.history)), (200, 200, 0));
    let imported = texts(&new.history);
    assert!(imported.iter().all(|text| *text == before_the_write));
    assert_eq!(crashed.snapshot(), before);
}

#[test]
fn an_old_app_without_a_history_has_nothing_to_bring() {
    let new = Fixture::new();
    let old = OldApp::new();
    fs::write(old.path().join("settings_store.json"), b"{}").unwrap();
    // Its database was never set up, and then never made.
    fs::write(old.path().join("history.db"), b"").unwrap();
    assert_eq!(counts(&old.import(&new.history)), (0, 0, 0));
    fs::remove_file(old.path().join("history.db")).unwrap();
    assert_eq!(counts(&old.import(&new.history)), (0, 0, 0));
}
