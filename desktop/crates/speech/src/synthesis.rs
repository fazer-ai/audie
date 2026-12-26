use std::ops::Range;

use audie_user_text::UserText;
use serde::{Deserialize, Serialize};

use crate::{Cancel, SpeechError};

/// Turns text into sound.
pub trait Synthesizer: Send {
    fn info(&self) -> SynthesizerInfo;

    /// Gets ready before the first job, such as loading the model while the person still speaks.
    /// Optional: a job does it when nobody did.
    fn prepare(&mut self) -> Result<(), SpeechError> {
        Ok(())
    }

    /// Hands the sound to `sink` as it is made. Returns once everything was handed over, or once the
    /// sink or `cancel` said to stop.
    fn synthesize(
        &mut self,
        request: &TtsRequest,
        sink: &mut dyn TtsSink,
        cancel: &Cancel,
    ) -> Result<(), SpeechError>;
}

/// Where the sound of one request goes.
pub trait TtsSink {
    /// One channel, from -1 to 1. `rate` is the same for a whole request. Blocks while the queue is
    /// full, which is what keeps a fast engine from filling the memory.
    fn audio(&mut self, pcm: &[f32], rate: u32) -> Flow;

    /// Words come in the order of the text. They may come after the sound they mark.
    fn word(&mut self, word: WordMark);
}

/// Whether the sink wants more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    Continue,
    Stop,
}

/// When a word is spoken.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WordMark {
    /// Bytes of [`TtsRequest::text`], on character boundaries.
    pub text: Range<usize>,
    /// Samples since the first one of the request, at the rate of the sound and after the speed.
    pub samples: Range<u64>,
}

/// One piece of text to speak.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TtsRequest {
    pub text: UserText,
    /// The id of one of [`SynthesizerInfo::voices`].
    pub voice: String,
    /// The language of the text (`en`), when it is not the one of the voice.
    pub language: Option<String>,
    pub speed: Speed,
}

/// How fast to speak, as a percentage of the voice's own speed: 150 is 1.5x.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Speed(pub u16);

impl Speed {
    pub const NORMAL: Self = Self(100);

    #[must_use]
    pub fn factor(self) -> f32 {
        f32::from(self.0) / 100.0
    }
}

impl Default for Speed {
    fn default() -> Self {
        Self::NORMAL
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SynthesizerInfo {
    pub voices: Vec<VoiceInfo>,
    pub word_timing: WordTiming,
    pub runs: Runs,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceInfo {
    pub id: String,
    pub name: String,
    /// The language it speaks (`pt-BR`).
    pub language: String,
}

/// Whether the engine says when each word is spoken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WordTiming {
    /// The caller estimates from the text.
    None,
    WithAudio,
    AfterAudio,
}

/// Where the work happens. The app never picks a remote engine by itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "where", rename_all = "camelCase")]
pub enum Runs {
    OnDevice,
    Remote { host: String },
}
