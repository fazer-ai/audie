use audie_user_text::UserText;

use crate::{Cancel, Runs, SpeechError};

/// Turns sound into text.
pub trait Transcriber: Send {
    fn info(&self) -> TranscriberInfo;

    /// Gets ready before the first job, such as loading the model while the person still speaks.
    /// Optional: a job does it when nobody did.
    fn prepare(&mut self) -> Result<(), SpeechError> {
        Ok(())
    }

    /// `pcm` is one channel at [`TRANSCRIPTION_RATE`](crate::TRANSCRIPTION_RATE), from -1 to 1. No
    /// speech is a transcript with no text, not an error.
    fn transcribe(
        &mut self,
        pcm: &[f32],
        options: &SttOptions,
        cancel: &Cancel,
    ) -> Result<Transcript, SpeechError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranscriberInfo {
    /// Language codes (`pt-BR` or `pt`). Empty means the engine does not say.
    pub languages: Vec<String>,
    /// Finds the language by itself when none is given.
    pub detects_language: bool,
    pub runs: Runs,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SttOptions {
    /// None lets the engine tell.
    pub language: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transcript {
    /// As the engine wrote it, before the clean-up.
    pub text: UserText,
    /// The language found or used, when the engine says it.
    pub language: Option<String>,
}
