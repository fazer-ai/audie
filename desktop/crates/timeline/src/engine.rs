//! What a speech engine reports about time.

use std::ops::Range;

/// A word the engine reports, relative to one synthesis call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineWord {
    /// Bytes in the text given to that call, on character boundaries.
    pub text: Range<usize>,
    /// Samples since the first sample the call produced, at `sample_rate`.
    pub start: u64,
    /// None when the engine only knows the start (Mac voices): the next word's
    /// start or the end of the audio closes it.
    pub end: Option<u64>,
    pub sample_rate: u32,
}
