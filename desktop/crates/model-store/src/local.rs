//! Files already on this computer that are the bytes of a catalog file, under any name.

use std::fs;
use std::path::{Path, PathBuf};

use crate::jobs::Job;
use crate::layout::{Staged, delete_if_there, size_of};
use crate::partial::file_digest;
use crate::{ModelFile, StoreError};

/// Folders under each place looked into: the models, and one more level inside a model.
const DEPTH: u32 = 3;

/// Every regular file under some folders, with its size. Taken once per job.
#[derive(Debug, Default)]
pub(crate) struct LocalFiles {
    found: Vec<(PathBuf, u64)>,
}

impl LocalFiles {
    /// Lists the files under `folders`. Hidden folders and links are left out, and a folder that
    /// cannot be read counts as empty: the file is downloaded then.
    pub fn under<'a>(folders: impl IntoIterator<Item = &'a Path>) -> Self {
        let mut files = Self::default();
        for folder in folders {
            files.add(folder, DEPTH);
        }
        files
    }

    /// Whether some file has the right size, which is cheap to know and nearly always enough.
    pub fn may_have(&self, file: &ModelFile) -> bool {
        self.candidates(file).next().is_some()
    }

    /// Copies the first file with the right bytes to its place in staging. Says whether there was
    /// one. The copy is what gets checked, since the original belongs to someone else and may change.
    pub fn copy_to(&self, file: &ModelFile, to: &Staged, job: &Job) -> Result<bool, StoreError> {
        for path in self.candidates(file) {
            job.check()?;
            if let Err(error) = fs::copy(path, &to.copy) {
                tracing::debug!(file = file.name, %error, "a local copy failed");
                delete_if_there(&to.copy)?;
                continue;
            }
            let digest = file_digest(&to.copy, job);
            if digest.as_ref().is_ok_and(|digest| *digest == file.sha256) {
                fs::rename(&to.copy, &to.whole)?;
                return Ok(true);
            }
            fs::remove_file(&to.copy)?;
            digest?;
        }
        Ok(false)
    }

    fn candidates(&self, file: &ModelFile) -> impl Iterator<Item = &Path> {
        let same_size = |(_, size): &&(PathBuf, u64)| *size == file.size;
        self.found
            .iter()
            .filter(same_size)
            .map(|(path, _)| path.as_path())
    }

    fn add(&mut self, folder: &Path, depth: u32) {
        let Ok(entries) = fs::read_dir(folder) else {
            return;
        };
        for entry in entries.flatten() {
            let hidden = entry.file_name().to_string_lossy().starts_with('.');
            let Some(kind) = entry.file_type().ok().filter(|_| !hidden) else {
                continue;
            };
            if kind.is_dir() && depth > 1 {
                self.add(&entry.path(), depth - 1);
            } else if kind.is_file()
                && let Some(size) = size_of(&entry.path())
            {
                self.found.push((entry.path(), size));
            }
        }
    }
}
