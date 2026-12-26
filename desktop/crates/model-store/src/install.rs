//! The work of one installation: every file from this computer or from its server, checked, and then
//! the whole model at once in its place.

use std::fs;
use std::io::Read;
use std::time::{Duration, Instant};

use crate::disk::DiskSpace;
use crate::http::{Failure, Http, Reply, cut};
use crate::jobs::Task;
use crate::layout::{Layout, Staged, size_of};
use crate::local::LocalFiles;
use crate::partial::{CHUNK, Partial, file_digest};
use crate::retry::Attempts;
use crate::{ModelFile, ModelState, Progress, RetryPolicy, StoreError};

/// Left free on the disk, so a model never takes the last of it from the person's own work.
const KEEP_FREE: u64 = 200 * 1024 * 1024;

const REPORT_EVERY: Duration = Duration::from_millis(100);

pub(crate) struct Installation<'a> {
    pub task: &'a Task<'a>,
    pub layout: &'a Layout,
    pub disk: &'a dyn DiskSpace,
    pub local: LocalFiles,
}

/// The bytes in place, told at a pace a window can follow.
struct Meter<'a> {
    task: &'a Task<'a>,
    /// Bytes of the files that are done.
    before: u64,
    total: u64,
    last: Option<Instant>,
}

impl Installation<'_> {
    /// Uses only files of this computer. Fails with [`StoreError::NotInstalled`], before writing
    /// anything, when one is clearly not here.
    pub fn without_network(&self) -> Result<(), StoreError> {
        let is_near = |file: &ModelFile| {
            let staged = self.layout.staged(self.task.model, file);
            size_of(&staged.whole).is_some() || self.local.may_have(file)
        };
        let near = self.task.model.files.iter().all(is_near);
        if near && self.gather()?.is_empty() {
            return self.finish();
        }
        Err(StoreError::NotInstalled)
    }

    /// Fetches what this computer does not have.
    pub fn with_downloads(&self, http: &Http, retry: RetryPolicy) -> Result<(), StoreError> {
        let missing = self.gather()?;
        let total = self.task.model.size();
        let mut meter = Meter {
            task: self.task,
            before: total - missing.iter().map(|f| f.size).sum::<u64>(),
            total,
            last: None,
        };
        for file in missing {
            self.fetch(file, http, retry, &mut meter)?;
            meter.before += file.size;
        }
        self.finish()
    }

    /// Checks what waits in staging and copies what is somewhere else on this computer. Returns the
    /// files still missing.
    fn gather(&self) -> Result<Vec<&ModelFile>, StoreError> {
        self.task.tell(ModelState::Verifying);
        fs::create_dir_all(self.layout.staging(self.task.model))?;
        self.check_space()?;
        let mut missing = Vec::new();
        for file in &self.task.model.files {
            let staged = self.layout.staged(self.task.model, file);
            if !self.is_staged(file, &staged)?
                && !self.local.copy_to(file, &staged, self.task.job())?
            {
                missing.push(file);
            }
        }
        Ok(missing)
    }

    fn is_staged(&self, file: &ModelFile, staged: &Staged) -> Result<bool, StoreError> {
        if size_of(&staged.whole).is_none() {
            return Ok(false);
        }
        if file_digest(&staged.whole, self.task.job())? == file.sha256 {
            return Ok(true);
        }
        fs::remove_file(&staged.whole)?;
        Ok(false)
    }

    fn check_space(&self) -> Result<(), StoreError> {
        let files = self.task.model.files.iter();
        let to_write: u64 = files
            .map(|file| file.size - self.layout.staged_bytes(self.task.model, file))
            .sum();
        let needed = to_write + KEEP_FREE;
        let available = self.disk.available(self.layout.root())?;
        if to_write > 0 && available < needed {
            return Err(StoreError::NotEnoughSpace { needed, available });
        }
        Ok(())
    }

    fn fetch(
        &self,
        file: &ModelFile,
        http: &Http,
        retry: RetryPolicy,
        meter: &mut Meter<'_>,
    ) -> Result<(), StoreError> {
        let staged = self.layout.staged(self.task.model, file);
        let mut partial = Partial::open(&staged.part, self.task.job())?;
        let mut attempts = Attempts::new(retry, partial.len());
        while let Err(failure) = self.attempt(file, http, &mut partial, meter) {
            // A cancel shuts the connection, which looks like any other failure.
            self.task.job().check()?;
            let (error, after) = match failure {
                Failure::Lasting(error) => return Err(error),
                Failure::Passing { error, after } => (error, after),
            };
            let Some(wait) = attempts.failed(partial.len(), after) else {
                return Err(error);
            };
            tracing::info!(file = file.name, %error, ?wait, "trying the download again");
            self.task.job().pause(wait)?;
        }
        partial.close()?;
        Ok(fs::rename(&staged.part, &staged.whole)?)
    }

    /// One try at the bytes that are missing, and the check of the whole file.
    fn attempt(
        &self,
        file: &ModelFile,
        http: &Http,
        partial: &mut Partial,
        meter: &mut Meter<'_>,
    ) -> Result<(), Failure> {
        let wrong = || StoreError::WrongContent {
            file: file.name.clone(),
        };
        let again = |error| Failure::Passing { error, after: None };
        // Whether all of it came in this answer. Pieces of different answers, or of another day, may
        // be of different files, and then a clean start is worth a try.
        let mut in_one_piece = false;
        if partial.len() < file.size {
            let (from, body) = match http.get(file, partial.len())? {
                Reply::Bytes { from, body } => (from, body),
                Reply::NoSuchRange => {
                    partial.clear()?;
                    return Err(again(wrong()));
                }
            };
            in_one_piece = from == 0;
            if from != partial.len() {
                partial.clear()?;
                if !in_one_piece {
                    return Err(again(wrong()));
                }
            }
            self.receive(file, body, partial, meter)?;
        }
        if partial.digest() == file.sha256 {
            return Ok(());
        }
        partial.clear()?;
        Err(if in_one_piece {
            Failure::Lasting(wrong())
        } else {
            again(wrong())
        })
    }

    /// Writes the body to the end of the file. What arrived before a failure stays.
    fn receive(
        &self,
        file: &ModelFile,
        mut body: Box<dyn Read>,
        partial: &mut Partial,
        meter: &mut Meter<'_>,
    ) -> Result<(), Failure> {
        meter.show(partial.len());
        let mut buffer = vec![0; CHUNK];
        loop {
            self.task.job().check()?;
            let read = body.read(&mut buffer).map_err(cut)?;
            if read == 0 {
                break;
            }
            if partial.len() + read as u64 > file.size {
                partial.clear()?;
                let file = file.name.clone();
                return Err(StoreError::WrongContent { file }.into());
            }
            partial.append(&buffer[..read])?;
            meter.show(partial.len());
        }
        if partial.len() < file.size {
            return Err(Failure::Passing {
                error: StoreError::Connection {
                    detail: "the answer ended early".into(),
                },
                after: None,
            });
        }
        Ok(())
    }

    fn finish(&self) -> Result<(), StoreError> {
        // The last moment for a cancel. After it the model is there.
        self.task.job().check()?;
        Ok(self.layout.install_staged(self.task.model)?)
    }
}

impl Meter<'_> {
    /// `current` is the bytes of the file that is arriving.
    fn show(&mut self, current: u64) {
        let now = Instant::now();
        let done = self.before + current;
        if done == self.total || is_due(self.last, now) {
            self.last = Some(now);
            self.task.tell(ModelState::Downloading(Progress {
                done,
                total: self.total,
            }));
        }
    }
}

fn is_due(last: Option<Instant>, now: Instant) -> bool {
    last.is_none_or(|last| now.saturating_duration_since(last) >= REPORT_EVERY)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_is_told_at_a_pace() {
        let start = Instant::now();
        assert!(is_due(None, start));
        assert!(!is_due(Some(start), start + REPORT_EVERY / 2));
        assert!(is_due(Some(start), start + REPORT_EVERY));
    }
}
