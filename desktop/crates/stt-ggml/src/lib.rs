//! Speech to text and voice detection on this computer, over transcribe.cpp (ggml).
//!
//! [`Runtime::start`] registers the processors this process may use, once. It then loads a
//! [`GgmlTranscriber`], which is an [`audie_speech::Transcriber`], and a [`SileroDetector`], which
//! is an [`audie_dictation::vad::SpeechDetector`]. Models are files the caller already has.
//!
//! [`LongDecode`] cuts a long recording at its pauses and decodes it while the person still speaks,
//! and [`decode_clip`] does the same to one that is already whole. Both take any `Transcriber`. A
//! model that is not [`long_form`](GgmlTranscriber::traits) needs them past 30 to 40 seconds.
//!
//! A fault in a GPU driver ends the whole process, so whoever uses [`Compute::Gpu`] runs in a
//! process of its own. The library writes its messages to the `log` crate, target
//! `transcribe_cpp`. They never hold what was said.

mod cancel;
mod detector;
mod error;
mod language;
mod long;
mod runtime;
mod transcriber;

pub use detector::SileroDetector;
pub use long::{ChunkTurns, LongDecode, decode_clip};
pub use runtime::{Compute, Runtime};
pub use transcriber::GgmlTranscriber;
