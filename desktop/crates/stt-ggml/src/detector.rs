//! Silero as the voice detector of `audie-dictation`.

use std::num::NonZeroUsize;

use audie_dictation::SAMPLE_RATE;
use audie_dictation::vad::{SpeechDetector, VadError};
use transcribe_cpp::{Model, VadInfo, VadSession, VadSessionOptions};

/// Gives each frame the probability of holding speech. It remembers the frames before, so each
/// recording that goes on at the same time needs one of its own.
#[derive(Debug)]
pub struct SileroDetector {
    session: VadSession,
    frame: NonZeroUsize,
}

impl SileroDetector {
    pub(crate) fn new(model: &Model) -> Result<Self, VadError> {
        let engine = |error: transcribe_cpp::Error| VadError::Detector(error.into());
        let frame = frame_samples(&model.vad_info().map_err(engine)?)?;
        // The model is too small to share between threads.
        let session = model
            .vad_session_with(&VadSessionOptions { n_threads: 1 })
            .map_err(engine)?;
        Ok(Self { session, frame })
    }
}

impl SpeechDetector for SileroDetector {
    fn frame_samples(&self) -> NonZeroUsize {
        self.frame
    }

    fn score(&mut self, frames: &[f32]) -> Result<Vec<f32>, VadError> {
        self.session
            .stream_feed(frames)
            .map(|result| result.probs)
            .map_err(|error| VadError::Detector(error.into()))
    }

    fn reset(&mut self) {
        self.session.stream_reset();
    }
}

/// The frame of a detector that takes the audio of `audie-dictation`.
fn frame_samples(info: &VadInfo) -> Result<NonZeroUsize, VadError> {
    let rate = usize::try_from(info.sample_rate).ok();
    usize::try_from(info.frame_samples)
        .ok()
        .and_then(NonZeroUsize::new)
        .filter(|_| rate == Some(SAMPLE_RATE))
        .ok_or_else(|| {
            let (hz, frame) = (info.sample_rate, info.frame_samples);
            VadError::Detector(format!("unsupported: {hz} Hz, {frame} samples a frame").into())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(sample_rate: i32, frame_samples: i32) -> Option<usize> {
        let mut info = VadInfo::default();
        info.sample_rate = sample_rate;
        info.frame_samples = frame_samples;
        super::frame_samples(&info).ok().map(NonZeroUsize::get)
    }

    #[test]
    fn only_a_detector_for_our_audio_is_taken() {
        assert_eq!(frame(16_000, 512), Some(512));
        assert_eq!(frame(8_000, 256), None);
        assert_eq!(frame(16_000, 0), None);
        assert_eq!(frame(16_000, -1), None);
    }
}
