//! Where things are under the root, and what their presence means.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::{Catalog, ModelEntry, ModelFile, ModelState};

/// A file still arriving. No file of a catalog may end like this.
pub(crate) const PART_SUFFIX: &str = ".part";

const STAGING: &str = ".staging";
/// What is on its way out. A folder is moved here before it is deleted, so half a model is never
/// where an installed one goes.
const TRASH: &str = ".trash";

#[derive(Debug, Clone)]
pub(crate) struct Layout {
    root: PathBuf,
}

/// The two places of one file while its model is not installed.
#[derive(Debug, Clone)]
pub(crate) struct Staged {
    /// Checked.
    pub whole: PathBuf,
    /// Arriving from the network.
    pub part: PathBuf,
    /// Copied from another folder and not checked yet. Apart from `part`, which may hold hours of
    /// download.
    pub copy: PathBuf,
}

impl Layout {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn installed(&self, model: &ModelEntry) -> PathBuf {
        self.root.join(&model.id)
    }

    pub fn staging(&self, model: &ModelEntry) -> PathBuf {
        self.root.join(STAGING).join(&model.id)
    }

    pub fn staged(&self, model: &ModelEntry, file: &ModelFile) -> Staged {
        let folder = self.staging(model);
        Staged {
            part: folder.join(format!("{}{PART_SUFFIX}", file.name)),
            copy: folder.join(format!("{}.copy{PART_SUFFIX}", file.name)),
            whole: folder.join(&file.name),
        }
    }

    /// Bytes of a file that wait in staging.
    pub fn staged_bytes(&self, model: &ModelEntry, file: &ModelFile) -> u64 {
        let staged = self.staged(model, file);
        let found = size_of(&staged.whole).or_else(|| size_of(&staged.part));
        found.unwrap_or(0).min(file.size)
    }

    /// What the disk says, by names and sizes. Reading every byte is a job of its own.
    pub fn state(&self, model: &ModelEntry) -> ModelState {
        let folder = self.installed(model);
        let sizes = || model.files.iter().map(|f| size_of(&folder.join(&f.name)));
        if sizes().eq(model.files.iter().map(|f| Some(f.size))) {
            ModelState::Installed
        } else if folder.exists() {
            ModelState::Damaged
        } else {
            let waiting = model.files.iter().map(|f| self.staged_bytes(model, f));
            ModelState::NotInstalled {
                resumable: waiting.sum(),
            }
        }
    }

    /// Puts the staged files in place of whatever is installed, in one rename.
    pub fn install_staged(&self, model: &ModelEntry) -> io::Result<()> {
        let old = self.trash(&self.installed(model))?;
        fs::rename(self.staging(model), self.installed(model))?;
        if let Some(Err(error)) = old.map(delete) {
            // The new model is in place, and the next start empties the trash.
            tracing::warn!(model = model.id, %error, "the replaced files are still there");
        }
        Ok(())
    }

    /// Removes the model and anything a download of it left.
    pub fn remove(&self, model: &ModelEntry) -> io::Result<()> {
        for folder in [self.installed(model), self.staging(model)] {
            self.trash(&folder)?.map_or(Ok(()), delete)?;
        }
        Ok(())
    }

    /// Makes the folders of the store.
    pub fn create(&self) -> io::Result<()> {
        fs::create_dir_all(self.root.join(STAGING))
    }

    /// Deletes what no job will ever finish or use: the trash, staged files the catalog no longer has
    /// and the installed `retired` models.
    pub fn sweep(&self, catalog: &Catalog, retired: &[String]) -> io::Result<()> {
        delete_if_there(&self.root.join(TRASH))?;
        for id in retired {
            self.trash(&self.root.join(id))?.map_or(Ok(()), delete)?;
        }
        for folder in children(&self.root.join(STAGING))? {
            let model = catalog.models().iter().find(|m| self.staging(m) == folder);
            let Some(model) = model else {
                delete(folder)?;
                continue;
            };
            let expected: Vec<PathBuf> = model
                .files
                .iter()
                .map(|f| self.staged(model, f))
                .flat_map(|staged| [staged.whole, staged.part])
                .collect();
            for path in children(&folder)? {
                if !expected.contains(&path) {
                    delete(path)?;
                }
            }
        }
        Ok(())
    }

    /// Moves a folder of the root to the trash and says where it is, if it was there.
    fn trash(&self, folder: &Path) -> io::Result<Option<PathBuf>> {
        let Some(name) = folder.file_name().filter(|_| folder.exists()) else {
            return Ok(None);
        };
        let trash = self.root.join(TRASH);
        fs::create_dir_all(&trash)?;
        let target = trash.join(name);
        delete_if_there(&target)?;
        fs::rename(folder, &target)?;
        Ok(Some(target))
    }
}

/// The size of a regular file, or `None` when there is none.
pub(crate) fn size_of(path: &Path) -> Option<u64> {
    let found = fs::metadata(path).ok()?;
    found.is_file().then_some(found.len())
}

fn children(folder: &Path) -> io::Result<Vec<PathBuf>> {
    fs::read_dir(folder)?
        .map(|entry| entry.map(|e| e.path()))
        .collect()
}

pub(crate) fn delete_if_there(path: &Path) -> io::Result<()> {
    if path.exists() {
        delete(path.to_owned())?;
    }
    Ok(())
}

fn delete(path: PathBuf) -> io::Result<()> {
    if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}
