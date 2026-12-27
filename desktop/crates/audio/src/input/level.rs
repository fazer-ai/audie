/// How loud a piece of sound is, from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Level {
    /// The average power, which is what a voice sounds like.
    pub rms: f32,
    /// The loudest sample. At 1 the microphone is clipping.
    pub peak: f32,
}

/// Below this a meter shows nothing: the noise of a quiet room.
const FLOOR_DB: f32 = -60.0;

impl Level {
    pub(super) fn of(pcm: &[f32]) -> Self {
        let power: f32 = pcm.iter().map(|sample| sample * sample).sum();
        Self {
            rms: (power / pcm.len().max(1) as f32).sqrt().min(1.0),
            peak: pcm
                .iter()
                .fold(0.0_f32, |peak, sample| peak.max(sample.abs()))
                .min(1.0),
        }
    }

    /// Where a meter stands, from 0 to 1. It follows the ear, so speech fills the middle of it.
    #[must_use]
    pub fn meter(self) -> f32 {
        let db = 20.0 * self.rms.log10();
        ((db - FLOOR_DB) / -FLOOR_DB).clamp(0.0, 1.0)
    }
}
