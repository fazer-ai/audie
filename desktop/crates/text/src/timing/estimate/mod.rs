//! Estimated word timings, for engines that do not report them.
//!
//! Each spoken word weighs its estimated syllables, its letters and the
//! symbols read aloud inside it, each punctuation mark a pause, and the
//! chunk's audible stretch is shared out by weight. Once the audio is known,
//! each pause moves onto the nearest silence. The constants are calibrated
//! against Kokoro's own durations on the pt-BR and English
//! corpora of `language/corpus/`.

mod audio;
mod pace;
mod spread;
#[cfg(test)]
mod tests;
mod weights;

pub(super) use audio::{silences, useful_range};
pub use pace::ReadPace;
pub(super) use spread::{Weight, distribute, distribute_fitted, max_shift, total_weight};
pub(super) use weights::{PAUSE_PARAGRAPH, spoken_words};
