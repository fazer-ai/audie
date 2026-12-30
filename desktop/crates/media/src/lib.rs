//! The sound of an audio or video file, one channel at the rate the transcription takes.
//!
//! [`MediaFile`] decodes as it is read, so a file of hours takes no more memory than a short one. The
//! file is only read, and what it is comes from its bytes, never from its name.

mod counted;
mod decoder;

use std::fs::File;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use audie_audio::Resampler;

use counted::Counted;
use decoder::Decoder;

/// Endings of what can be opened, for the dialog that picks files.
pub const EXTENSIONS: &[&str] = &[
    "aac", "aif", "aifc", "aiff", "flac", "m4a", "m4b", "m4v", "mka", "mkv", "mov", "mp3", "mp4",
    "oga", "ogg", "opus", "wav", "webm",
];

/// Why a file gave no sound. No message has the name or the path of the file.
#[derive(Debug, thiserror::Error)]
pub enum MediaError {
    #[error("the file could not be read: {0}")]
    Unreadable(#[from] io::Error),
    #[error("the file is not of a kind that can be decoded")]
    Unsupported,
    #[error("the file has no sound")]
    NoSound,
}

impl MediaError {
    /// The stable code the UI looks the sentence up by.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Unreadable(_) => "file_unreadable",
            Self::Unsupported => "file_unsupported",
            Self::NoSound => "file_no_sound",
        }
    }
}

/// An open file. One that was cut short gives what it has, and says so at the end.
pub struct MediaFile {
    decoder: Decoder,
    position: counted::Position,
    /// With the rate it converts from.
    resampler: Option<(u32, Resampler)>,
    rate: u32,
    /// One channel, before the change of rate.
    mono: Vec<f32>,
    has_ended: bool,
}

impl MediaFile {
    /// `rate` is what [`read`](Self::read) gives.
    pub fn open(path: &Path, rate: u32) -> Result<Self, MediaError> {
        // A folder can be dropped on the window, and opening a pipe waits for whoever writes to it.
        let about = path.metadata()?;
        if !about.is_file() {
            return Err(MediaError::Unsupported);
        }
        let (file, position) = Counted::new(File::open(path)?, about.len());
        let decoder = guarded(|| Decoder::open(file))?;
        Ok(Self {
            decoder,
            position,
            resampler: None,
            rate,
            mono: Vec::new(),
            has_ended: false,
        })
    }

    /// Adds the next piece to `out`, which may be empty. False at the end.
    pub fn read(&mut self, out: &mut Vec<f32>) -> Result<bool, MediaError> {
        if self.has_ended {
            return Ok(false);
        }
        self.mono.clear();
        let decoded = guarded(|| self.decoder.read(&mut self.mono))?;
        let Some(from) = decoded else {
            self.has_ended = true;
            self.end_resampler(out)?;
            return if self.decoder.has_given_sound() {
                Ok(false)
            } else if self.decoder.was_cut_short() {
                Err(io::Error::from(io::ErrorKind::UnexpectedEof).into())
            } else {
                Err(MediaError::NoSound)
            };
        };
        if self
            .resampler
            .as_ref()
            .is_none_or(|(rate, _)| *rate != from)
        {
            self.end_resampler(out)?;
            self.resampler = Some((from, Resampler::new(from, self.rate).map_err(unusual_rate)?));
        }
        if let Some((_, resampler)) = &mut self.resampler {
            resampler.push(&self.mono, out).map_err(unusual_rate)?;
        }
        Ok(true)
    }

    /// Whether there was more that could not be read, once [`read`](Self::read) is at the end.
    #[must_use]
    pub fn was_cut_short(&self) -> bool {
        self.decoder.was_cut_short()
    }

    /// How much of the file was read, from 0 to 1.
    #[must_use]
    pub fn progress(&self) -> f32 {
        self.position.part()
    }

    fn end_resampler(&mut self, out: &mut Vec<f32>) -> Result<(), MediaError> {
        match self.resampler.take() {
            Some((_, resampler)) => resampler.finish(out).map_err(unusual_rate),
            None => Ok(()),
        }
    }
}

fn unusual_rate(error: audie_audio::AudioError) -> MediaError {
    tracing::error!(%error, "the sound of a file could not change its rate");
    MediaError::Unsupported
}

/// The bytes come from anywhere, and a decoder that panics on them only loses this file.
fn guarded<T>(work: impl FnOnce() -> Result<T, MediaError>) -> Result<T, MediaError> {
    catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| {
        tracing::error!("a decoder panicked");
        Err(MediaError::Unsupported)
    })
}

#[cfg(test)]
mod tests;
