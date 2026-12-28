use serde::{Deserialize, Serialize};

/// Why an engine did not answer. `detail` is for the log and never holds user text.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SpeechError {
    #[error("the job was cancelled")]
    Cancelled,
    #[error("the model is not installed")]
    ModelMissing,
    #[error("the model did not load: {detail}")]
    LoadFailed { detail: String },
    /// The engine uses instructions this computer does not have.
    #[error("the processor is too old for the engine")]
    ProcessorTooOld,
    /// The version for Intel on a Mac with an Apple chip: Rosetta has no such instructions either.
    #[error("the engine needs the version for Apple chips")]
    IntelOnApple,
    #[error("the engine failed: {detail}")]
    Failed { detail: String },
    /// The worker process ended or stopped answering. The next job starts another.
    #[error("the engine stopped: {detail}")]
    EngineStopped { detail: String },
    #[error("the engine has no voice {voice}")]
    UnknownVoice { voice: String },
    #[error("the engine does not speak {language}")]
    UnsupportedLanguage { language: String },
    #[error("no connection")]
    Offline,
    #[error("signed out")]
    SignedOut,
    #[error("the plan has no minutes left")]
    NoMinutesLeft,
}

impl SpeechError {
    /// The stable code the UI looks the sentence up by.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Cancelled => "speech_cancelled",
            Self::ModelMissing => "model_missing",
            Self::LoadFailed { .. } => "model_not_loaded",
            Self::ProcessorTooOld => "processor_too_old",
            Self::IntelOnApple => "intel_on_apple",
            Self::Failed { .. } => "engine_failed",
            Self::EngineStopped { .. } => "engine_stopped",
            Self::UnknownVoice { .. } => "unknown_voice",
            Self::UnsupportedLanguage { .. } => "unsupported_language",
            Self::Offline => "offline",
            Self::SignedOut => "signed_out",
            Self::NoMinutesLeft => "no_minutes_left",
        }
    }
}
