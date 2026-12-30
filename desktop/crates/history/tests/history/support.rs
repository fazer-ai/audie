use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use audie_history::{AudioFile, History, NewDictation, NewReading};
use audie_user_text::UserText;
use jiff::Timestamp;
use tempfile::TempDir;

/// A folder with a history in it, deleted at the end of the test.
pub struct Fixture {
    folder: TempDir,
    pub history: History,
}

impl Fixture {
    pub fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let history = History::open(folder.path()).unwrap();
        Self { folder, history }
    }

    pub fn path(&self) -> &Path {
        self.folder.path()
    }

    /// Closes the history and opens it again, as a new start of the app does.
    pub fn restart(self) -> Self {
        self.restart_after(|_| {})
    }

    /// The same, with something done to the folder while the app is closed.
    pub fn restart_after(self, change: impl FnOnce(&Path)) -> Self {
        let Self { folder, history } = self;
        drop(history);
        change(folder.path());
        let history = History::open(folder.path()).unwrap();
        Self { folder, history }
    }

    pub fn audio_with(&self, sound: &[u8]) -> AudioFile {
        let file = self.history.new_audio_file().unwrap();
        fs::write(file.path(), sound).unwrap();
        file
    }

    pub fn audio_files(&self) -> Vec<PathBuf> {
        fs::read_dir(self.path().join("history-audio"))
            .unwrap()
            .map(|file| file.unwrap().path())
            .collect()
    }

    /// Whether any file of the history has these bytes in it.
    pub fn holds(&self, text: &str) -> bool {
        fs::read_dir(self.path())
            .unwrap()
            .map(|file| file.unwrap().path())
            .filter(|path| path.is_file())
            .any(|path| {
                fs::read(path)
                    .unwrap()
                    .windows(text.len())
                    .any(|bytes| bytes == text.as_bytes())
            })
    }
}

/// `seconds` after a fixed moment.
pub fn at(seconds: i64) -> Timestamp {
    Timestamp::from_second(1_800_000_000 + seconds).unwrap()
}

pub fn reading(seconds: i64, text: &str) -> NewReading {
    NewReading {
        at: at(seconds),
        text: UserText::new(text),
        source: None,
        voice: None,
        language: None,
        timeline: None,
        audio: None,
    }
}

pub fn dictation(seconds: i64, text: &str) -> NewDictation {
    NewDictation {
        at: at(seconds),
        raw: UserText::new(text),
        text: UserText::new(text),
        language: None,
        duration: Duration::from_secs(2),
        file: None,
        audio: None,
    }
}

/// The texts of the newest page, in order.
pub fn texts(history: &History) -> Vec<String> {
    texts_of(history, &audie_history::ListQuery::default())
}

pub fn texts_of(history: &History, query: &audie_history::ListQuery) -> Vec<String> {
    let page = history.list(query, 100).unwrap();
    page.entries
        .into_iter()
        .map(|entry| entry.preview.into_exposed())
        .collect()
}
