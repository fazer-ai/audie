//! A file that is written and hashed at the same time.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::jobs::Job;
use crate::{Sha256Digest, StoreError};

/// Large enough to be quick, small enough for a cancel to be noticed at once.
pub(crate) const CHUNK: usize = 128 * 1024;

pub(crate) struct Partial {
    file: File,
    hash: Sha256,
    len: u64,
}

impl Partial {
    /// Opens what an earlier download left, or an empty file. The bytes there are read again, to
    /// go on with the hash from them.
    pub fn open(path: &Path, job: &Job) -> Result<Self, StoreError> {
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;
        let (hash, len) = hash_to_end(&mut file, job)?;
        Ok(Self { file, hash, len })
    }

    pub fn len(&self) -> u64 {
        self.len
    }

    pub fn append(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.file.write_all(bytes)?;
        self.hash.update(bytes);
        self.len += bytes.len() as u64;
        Ok(())
    }

    pub fn clear(&mut self) -> io::Result<()> {
        self.file.set_len(0)?;
        self.file.seek(SeekFrom::Start(0))?;
        self.hash = Sha256::new();
        self.len = 0;
        Ok(())
    }

    pub fn digest(&self) -> Sha256Digest {
        digest_of(self.hash.clone())
    }

    /// Makes sure the bytes are on the disk, and closes the file so it can be renamed. Without it a
    /// power cut may leave a file with the right name and size, and nothing inside.
    pub fn close(self) -> io::Result<()> {
        self.file.sync_all()
    }
}

/// The digest of a whole file.
pub(crate) fn file_digest(path: &Path, job: &Job) -> Result<Sha256Digest, StoreError> {
    let (hash, _) = hash_to_end(&mut File::open(path)?, job)?;
    Ok(digest_of(hash))
}

fn hash_to_end(file: &mut File, job: &Job) -> Result<(Sha256, u64), StoreError> {
    let mut hash = Sha256::new();
    let mut len = 0;
    let mut buffer = vec![0; CHUNK];
    loop {
        job.check()?;
        let read = file.read(&mut buffer)?;
        if read == 0 {
            return Ok((hash, len));
        }
        hash.update(&buffer[..read]);
        len += read as u64;
    }
}

fn digest_of(hash: Sha256) -> Sha256Digest {
    <[u8; 32]>::from(hash.finalize()).into()
}
