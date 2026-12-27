//! Text to phonemes, by a program of its own.

mod conversation;
mod espeak;
mod process;

pub use espeak::Espeak;

use std::path::PathBuf;

use audie_speech::SpeechError;

use crate::Language;

/// Writes how a text sounds.
pub trait Phonemizer: Send {
    /// The International Phonetic Alphabet for each of `segments`, one answer for each, in order. A
    /// segment is a few words on one line, with no punctuation between them. Phonemes of more than
    /// one letter are tied with `^` (`t^ʃ`), and an answer may take more than one line.
    fn ipa(
        &mut self,
        language: Language,
        segments: &[&str],
    ) -> Result<Vec<String>, PhonemizerError>;
}

/// Why there are no phonemes. No variant holds text of the user.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PhonemizerError {
    /// A file the program needs is not there, so the app is not whole.
    #[error("not found: {}", path.display())]
    Missing { path: PathBuf },
    #[error("the program did not start: {detail}")]
    NotStarted { detail: String },
    /// It ended or closed its output in the middle of a job.
    #[error("the program stopped: {detail}")]
    Stopped { detail: String },
}

impl From<PhonemizerError> for SpeechError {
    fn from(error: PhonemizerError) -> Self {
        Self::Failed {
            detail: format!("phonemizer: {error}"),
        }
    }
}
