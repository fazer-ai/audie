//! What a speech engine does, with no engine in it.
//!
//! [`Transcriber`] turns sound into text and [`Synthesizer`] turns text into sound. Native engines
//! run in a worker process, and the app reaches them through a client that implements the same
//! traits, so the callers do not know the difference. A hosted engine implements them too.

mod cancel;
mod error;
mod recent;
mod synthesis;
mod transcription;

pub use cancel::Cancel;
pub use error::SpeechError;
pub use recent::Recent;
pub use synthesis::{
    Flow, Runs, Speed, Synthesizer, SynthesizerInfo, TtsRequest, TtsSink, VoiceInfo, WordMark,
    WordTiming,
};
pub use transcription::{SttOptions, Transcriber, TranscriberInfo, Transcript};

/// The sample rate every [`Transcriber`] takes, in one channel.
pub const TRANSCRIPTION_RATE: u32 = 16_000;
