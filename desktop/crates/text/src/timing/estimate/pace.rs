//! The speaking rate of a read.

/// Speaking rate a read starts from, in weight per second at speed 1. It
/// keeps the ratio the original 4.5 syllables per second had to Kokoro's
/// measured rate before letters and symbols weighed in (Kokoro now
/// measures about 10 per second, it measured about 5.7 then).
pub const INITIAL_WEIGHT_PER_SECOND: f64 = 8.0;

/// Speaking rate of a read, learned from its finished chunks: weight (in
/// syllables, with pauses) per sample of the read. Starts at
/// `INITIAL_WEIGHT_PER_SECOND` times the speed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReadPace {
    initial: f64,
    weight: f64,
    samples: f64,
}

impl ReadPace {
    pub fn new(speed: f32, read_rate: u32) -> Self {
        let speed = if speed.is_finite() && speed > 0.0 {
            speed as f64
        } else {
            1.0
        };
        Self {
            initial: INITIAL_WEIGHT_PER_SECOND * speed / read_rate.max(1) as f64,
            weight: 0.0,
            samples: 0.0,
        }
    }

    /// Weight per sample of the read.
    pub fn per_sample(&self) -> f64 {
        if self.samples > 0.0 && self.weight > 0.0 {
            self.weight / self.samples
        } else {
            self.initial
        }
    }

    /// Samples `weight` is expected to last.
    pub fn expected_samples(&self, weight: f64) -> u64 {
        (weight / self.per_sample()).round().max(0.0) as u64
    }

    /// Adds a finished chunk: `weight` spoken over `samples`.
    pub fn observe(&mut self, weight: f64, samples: u64) {
        if weight > 0.0 && samples > 0 {
            self.weight += weight;
            self.samples += samples as f64;
        }
    }
}
