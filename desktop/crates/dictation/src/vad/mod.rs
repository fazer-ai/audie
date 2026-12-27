//! Voice activity detection: the contract with a detector, and the [`SpeechGate`] that turns its
//! frame by frame scores into stretches of audio worth transcribing.
//!
//! The detector itself (Silero today) needs a model and a native library, so it lives elsewhere
//! and arrives here as a [`SpeechDetector`].

use std::error::Error;
use std::num::NonZeroUsize;

mod gate;

pub use gate::{Smoothing, SpeechGate, TailReport};

/// Gives each frame of audio a probability of being speech.
pub trait SpeechDetector: Send {
    /// Samples of 16 kHz mono audio in one frame.
    fn frame_samples(&self) -> NonZeroUsize;

    /// One probability per frame of `frames`, which holds whole frames only.
    ///
    /// Scoring carries on from the frames scored before, so a clip scored in pieces gets the same
    /// probabilities as one scored in one go.
    ///
    /// # Errors
    ///
    /// Whatever stopped the detector, usually as [`VadError::Detector`].
    fn score(&mut self, frames: &[f32]) -> Result<Vec<f32>, VadError>;

    /// Forgets the audio scored so far, before a new recording.
    fn reset(&mut self);
}

/// Why voice activity detection failed.
#[derive(Debug, thiserror::Error)]
pub enum VadError {
    /// The detector could not be loaded or run.
    #[error("the voice detector failed")]
    Detector(#[source] Box<dyn Error + Send + Sync>),
    /// The gate was given something other than one frame.
    #[error("expected a frame of {expected} samples, got {got}")]
    FrameSize { expected: usize, got: usize },
    /// The detector is out of step with the audio it was given.
    #[error("the voice detector returned {got} scores for {expected} frames")]
    ScoreCount { expected: usize, got: usize },
}

/// Scores whole frames and checks that the detector answered for each one.
pub(crate) fn score_frames(
    detector: &mut dyn SpeechDetector,
    frames: &[f32],
) -> Result<Vec<f32>, VadError> {
    let expected = frames.len() / detector.frame_samples();
    let scores = detector.score(frames)?;
    if scores.len() == expected {
        Ok(scores)
    } else {
        Err(VadError::ScoreCount {
            expected,
            got: scores.len(),
        })
    }
}
