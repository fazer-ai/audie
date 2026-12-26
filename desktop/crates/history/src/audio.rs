//! The sound files of the history, one folder of them beside the database.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use tempfile::TempPath;

/// A file to write the sound of a new entry to, as it is recorded or played. Dropped before an entry
/// takes it, it is deleted.
#[derive(Debug)]
pub struct AudioFile(TempPath);

impl AudioFile {
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.0
    }

    pub(crate) fn name(&self) -> Option<&str> {
        self.0.file_name().and_then(OsStr::to_str)
    }

    /// Leaves the file for the entry that now names it.
    pub(crate) fn keep(self) -> io::Result<()> {
        self.0.keep().map(drop).map_err(|error| error.error)
    }
}

pub(crate) struct AudioFolder(PathBuf);

impl AudioFolder {
    pub(crate) fn open(path: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&path)?;
        Ok(Self(path))
    }

    /// An empty file with a name of its own, readable only by the user.
    pub(crate) fn new_file(&self) -> io::Result<AudioFile> {
        tempfile::Builder::new()
            .prefix("")
            .rand_bytes(16)
            .suffix(".wav")
            .tempfile_in(&self.0)
            .map(|file| AudioFile(file.into_temp_path()))
    }

    pub(crate) fn path_of(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// Deletes the file of an entry that is gone. One that stays, because another program has it
    /// open, is an orphan for the next [`sweep`](Self::sweep).
    pub(crate) fn remove(&self, name: &str) {
        match fs::remove_file(self.path_of(name)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                tracing::warn!(%error, "could not delete a sound file of the history");
            }
            _ => {}
        }
    }

    /// Deletes the files no entry names: what a crash left. Only while no file is being written.
    pub(crate) fn sweep(&self, named: &HashSet<String>) -> io::Result<()> {
        for file in fs::read_dir(&self.0)? {
            let name = file?.file_name();
            match name.to_str() {
                Some(name) if !named.contains(name) => self.remove(name),
                _ => {}
            }
        }
        Ok(())
    }
}
