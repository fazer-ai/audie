//! What happens to audio and text in dictation, without a microphone, a model or a window.
//!
//! In the order a recording meets them:
//!
//! 1. [`vad`] keeps the frames that hold speech, with some audio around them.
//! 2. [`decode`] says whether a model streams, takes a recording whole or needs it cut, and
//!    [`chunking`] cuts it at pauses while the person still speaks.
//! 3. [`join_transcripts`] puts the chunks' texts back together and [`cleanup`] tidies the result.
//! 4. [`insertion`] fits it to the text around the cursor.
//!
//! Everything here is a plain function or a value owned by its caller: no settings, no globals, no
//! logging. A failure that does not stop the work is returned for the caller to report. Types that
//! hold what the person said or wrote do not implement `Debug`.

pub mod chunking;
pub mod cleanup;
pub mod decode;
pub mod insertion;
mod join;
mod script;
pub mod vad;

pub use join::join_transcripts;

/// Samples per second of every audio buffer in this crate: 16 kHz, mono.
pub const SAMPLE_RATE: usize = 16_000;
