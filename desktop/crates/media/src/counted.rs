//! How far into a file the decoder is. Not every format says how long it is, and the bytes always do.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use symphonia::core::io::MediaSource;

pub(crate) struct Counted {
    file: File,
    length: u64,
    at: Arc<AtomicU64>,
}

pub(crate) struct Position {
    length: u64,
    at: Arc<AtomicU64>,
}

impl Counted {
    pub(crate) fn new(file: File, length: u64) -> (Self, Position) {
        let at = Arc::new(AtomicU64::new(0));
        let position = Position {
            length,
            at: Arc::clone(&at),
        };
        (Self { file, length, at }, position)
    }
}

impl Position {
    pub(crate) fn part(&self) -> f32 {
        let at = self.at.load(Ordering::Relaxed);
        (at as f64 / self.length.max(1) as f64).min(1.0) as f32
    }
}

impl Read for Counted {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let read = self.file.read(buffer)?;
        self.at.fetch_add(read as u64, Ordering::Relaxed);
        Ok(read)
    }
}

impl Seek for Counted {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let at = self.file.seek(to)?;
        self.at.store(at, Ordering::Relaxed);
        Ok(at)
    }
}

impl MediaSource for Counted {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.length)
    }
}
