use std::time::{Duration, Instant};

use super::RECORDING_RATE;

/// The microphone is open and the recording may be worth nothing. Told once per recording each, for
/// the person to hear of it now and not after five minutes of speech.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureWarning {
    /// Nothing but zeros, which no open microphone gives: it is muted, or a headset is busy with
    /// another device.
    Silence,
    /// Much less sound arrives than time goes by.
    MissingSound,
}

const SILENCE_SAMPLES: usize = 2 * RECORDING_RATE as usize;
/// Time enough for the share to mean something.
const SHARE_AFTER: Duration = Duration::from_secs(3);
/// Of the sound that should have arrived.
const SHARE: f64 = 0.9;

/// Watches the sound of one recording for what no error tells.
#[derive(Default)]
pub(super) struct Health {
    /// When the first piece arrived: a microphone may take seconds to start.
    since: Option<Instant>,
    samples: usize,
    zeros: usize,
    told_silence: bool,
    told_missing: bool,
}

impl Health {
    pub(super) fn check(&mut self, pcm: &[f32], now: Instant) -> Option<CaptureWarning> {
        let since = *self.since.get_or_insert(now);
        self.samples += pcm.len();
        let ending = pcm.iter().rev().take_while(|sample| **sample == 0.0);
        let ending = ending.count();
        self.zeros = if ending == pcm.len() {
            self.zeros + ending
        } else {
            ending
        };

        if !self.told_silence && self.zeros >= SILENCE_SAMPLES {
            self.told_silence = true;
            return Some(CaptureWarning::Silence);
        }
        let elapsed = now.saturating_duration_since(since);
        let expected = elapsed.as_secs_f64() * f64::from(RECORDING_RATE);
        if !self.told_missing && elapsed >= SHARE_AFTER && (self.samples as f64) < expected * SHARE
        {
            self.told_missing = true;
            return Some(CaptureWarning::MissingSound);
        }
        None
    }
}
