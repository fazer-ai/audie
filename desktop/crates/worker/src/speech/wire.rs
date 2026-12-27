//! What the two ends say to each other. Sound and text of the user are the bytes of the message, so
//! none of these types holds them.

use audie_speech::{Runs, Speed, TranscriberInfo, WordMark};
use serde::{Deserialize, Serialize};

/// Where a model may run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Device {
    /// The engine picks.
    #[default]
    Auto,
    /// The engine must not even look for a GPU: a driver that crashes may do it while it starts.
    CpuOnly,
}

/// What to load in a new worker. `C` is what the engine needs to know: paths and options.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Load<C> {
    pub config: C,
    pub device: Device,
}

/// The answer to [`Load`].
#[derive(Serialize, Deserialize)]
pub(super) struct Opened<I> {
    pub(super) info: I,
    pub(super) on_gpu: bool,
}

/// The bytes are the sound. The answer is [`Heard`], with the text as its bytes.
#[derive(Serialize, Deserialize)]
pub(super) struct Transcribe {
    pub(super) language: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Heard {
    pub(super) language: Option<String>,
}

/// The bytes are the text. The answer is any number of [`Spoken`] and then nothing.
#[derive(Serialize, Deserialize)]
pub(super) struct Synthesize {
    pub(super) voice: String,
    pub(super) language: Option<String>,
    pub(super) speed: Speed,
}

#[derive(Serialize, Deserialize)]
pub(super) enum Spoken {
    /// The bytes are the sound.
    Audio {
        rate: u32,
    },
    Word(WordMark),
}

/// [`TranscriberInfo`] in a form that can be sent.
#[derive(Serialize, Deserialize)]
pub(super) struct WireTranscriberInfo {
    languages: Vec<String>,
    detects_language: bool,
    runs: Runs,
}

impl From<TranscriberInfo> for WireTranscriberInfo {
    fn from(info: TranscriberInfo) -> Self {
        let TranscriberInfo {
            languages,
            detects_language,
            runs,
        } = info;
        Self {
            languages,
            detects_language,
            runs,
        }
    }
}

impl From<WireTranscriberInfo> for TranscriberInfo {
    fn from(info: WireTranscriberInfo) -> Self {
        let WireTranscriberInfo {
            languages,
            detects_language,
            runs,
        } = info;
        Self {
            languages,
            detects_language,
            runs,
        }
    }
}
