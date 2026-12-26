//! Smoothing: decides which frames of a recording are kept, from a detector that only knows one
//! frame at a time.

use std::collections::VecDeque;
use std::num::NonZeroUsize;
use std::time::Duration;

use super::{SpeechDetector, VadError, score_frames};
use crate::SAMPLE_RATE;

/// How a [`SpeechGate`] turns scores into speech.
///
/// Durations become whole frames rounded up, so a detector with another frame size never gets
/// shorter ones than asked for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Smoothing {
    /// A frame scored above this is voiced.
    pub threshold: f32,
    /// Audio kept from before the speech started, so its first sound is not lost.
    pub pre_roll: Duration,
    /// How much voice in a row starts speech, so a click does not.
    pub onset: Duration,
    /// Audio kept after the voice stops, so soft endings and short pauses survive.
    pub tail: Duration,
}

impl Smoothing {
    /// For a recording transcribed after it ends or in chunks. The threshold is Silero's.
    pub const BATCH: Self = Self {
        threshold: 0.3,
        pre_roll: Duration::from_millis(450),
        onset: Duration::from_millis(60),
        tail: Duration::from_millis(450),
    };

    /// For a streaming model, which needs longer silences to close its sentences.
    pub const STREAMING: Self = Self {
        tail: Duration::from_millis(1650),
        ..Self::BATCH
    };
}

impl Default for Smoothing {
    fn default() -> Self {
        Self::BATCH
    }
}

fn whole_frames(duration: Duration, frame_samples: NonZeroUsize) -> usize {
    let samples = duration.as_millis() * SAMPLE_RATE as u128;
    let frames = samples.div_ceil(frame_samples.get() as u128 * 1000);
    usize::try_from(frames).unwrap_or(usize::MAX)
}

/// What the gate still held when a recording stopped.
///
/// Voiced frames in the withheld tail suggest, without proving, a last word cut off at the stop.
/// A clean report does not rule it out either: soft speech can score as noise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TailReport {
    /// Frames at the end that were never let through.
    pub withheld_frames: usize,
    /// How many of those the detector called voiced.
    pub withheld_voiced_frames: usize,
    /// Whether speech was still going on.
    pub in_speech: bool,
    /// Voiced frames counted towards a start of speech that was not confirmed.
    pub onset_frames: usize,
    /// Frames of tail still to be let through.
    pub tail_frames: usize,
}

struct WithheldFrame {
    samples: Vec<f32>,
    voiced: bool,
}

/// Lets through the frames of a recording that hold speech, plus a pre-roll and a tail.
///
/// Losing what someone said is worse than transcribing noise, so a frame the detector cannot score
/// goes through together with what was being held, and [`failure`](Self::failure) keeps the reason.
pub struct SpeechGate {
    detector: Box<dyn SpeechDetector>,
    threshold: f32,
    pre_roll_frames: usize,
    onset_frames: usize,
    tail_frames: usize,

    /// The latest frames not let through: the next pre-roll.
    withheld: VecDeque<WithheldFrame>,
    onset_count: usize,
    tail_left: usize,
    in_speech: bool,
    failure: Option<VadError>,
    /// Backs the slice `push` returns when it lets several frames through.
    released: Vec<f32>,
}

impl SpeechGate {
    /// A gate ready for its first recording.
    #[must_use]
    pub fn new(detector: Box<dyn SpeechDetector>, smoothing: Smoothing) -> Self {
        let mut gate = Self {
            detector,
            threshold: 0.0,
            pre_roll_frames: 0,
            onset_frames: 0,
            tail_frames: 0,
            withheld: VecDeque::new(),
            onset_count: 0,
            tail_left: 0,
            in_speech: false,
            failure: None,
            released: Vec::new(),
        };
        gate.restart(smoothing);
        gate
    }

    /// Forgets the last recording and gets ready for the next, keeping the loaded detector.
    pub fn restart(&mut self, smoothing: Smoothing) {
        let frame = self.detector.frame_samples();
        self.threshold = smoothing.threshold;
        self.pre_roll_frames = whole_frames(smoothing.pre_roll, frame);
        self.onset_frames = whole_frames(smoothing.onset, frame);
        self.tail_frames = whole_frames(smoothing.tail, frame);

        self.detector.reset();
        self.withheld.clear();
        self.onset_count = 0;
        self.tail_left = 0;
        self.in_speech = false;
        self.failure = None;
        self.released.clear();
    }

    /// Samples in the frames [`push`](Self::push) takes.
    #[must_use]
    pub fn frame_samples(&self) -> NonZeroUsize {
        self.detector.frame_samples()
    }

    /// Takes the next frame and returns the audio to keep, if any: this frame, or this frame and
    /// the pre-roll before it. A last partial frame goes in padded with zeros.
    pub fn push<'a>(&'a mut self, frame: &'a [f32]) -> Option<&'a [f32]> {
        let voiced = match self.is_voiced(frame) {
            Ok(voiced) => voiced,
            Err(error) => {
                self.failure.get_or_insert(error);
                return Some(self.release_with(frame));
            }
        };

        if self.in_speech {
            if voiced {
                self.tail_left = self.tail_frames;
                return Some(frame);
            }
            if self.tail_left > 0 {
                self.tail_left -= 1;
                return Some(frame);
            }
            self.in_speech = false;
        } else if voiced {
            self.onset_count += 1;
            if self.onset_count >= self.onset_frames {
                self.in_speech = true;
                self.onset_count = 0;
                self.tail_left = self.tail_frames;
                return Some(self.release_with(frame));
            }
        } else {
            self.onset_count = 0;
        }

        self.withhold(frame, voiced);
        None
    }

    /// The first reason the detector failed in this recording.
    #[must_use]
    pub fn failure(&self) -> Option<&VadError> {
        self.failure.as_ref()
    }

    /// What is held now. Read it after the last frame, for diagnostics.
    #[must_use]
    pub fn tail_report(&self) -> TailReport {
        TailReport {
            withheld_frames: self.withheld.len(),
            withheld_voiced_frames: self.withheld.iter().filter(|frame| frame.voiced).count(),
            in_speech: self.in_speech,
            onset_frames: self.onset_count,
            tail_frames: self.tail_left,
        }
    }

    fn is_voiced(&mut self, frame: &[f32]) -> Result<bool, VadError> {
        let expected = self.detector.frame_samples().get();
        if frame.len() != expected {
            return Err(VadError::FrameSize {
                expected,
                got: frame.len(),
            });
        }
        let scores = score_frames(self.detector.as_mut(), frame)?;
        Ok(scores.iter().any(|&score| score > self.threshold))
    }

    fn withhold(&mut self, frame: &[f32], voiced: bool) {
        self.withheld.push_back(WithheldFrame {
            samples: frame.to_vec(),
            voiced,
        });
        self.trim_withheld(self.pre_roll_frames.saturating_add(1));
    }

    fn release_with<'a>(&'a mut self, frame: &'a [f32]) -> &'a [f32] {
        self.trim_withheld(self.pre_roll_frames);
        if self.withheld.is_empty() {
            return frame;
        }
        self.released.clear();
        for held in self.withheld.drain(..) {
            self.released.extend(held.samples);
        }
        self.released.extend_from_slice(frame);
        &self.released
    }

    fn trim_withheld(&mut self, most: usize) {
        while self.withheld.len() > most {
            self.withheld.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: usize = 4;
    const VOICE: Option<f32> = Some(0.9);
    const NOISE: Option<f32> = Some(0.1);
    const BROKEN: Option<f32> = None;

    /// Replays a script of scores, `None` being a failure, then noise.
    struct Scripted(VecDeque<Option<f32>>);

    impl SpeechDetector for Scripted {
        fn frame_samples(&self) -> NonZeroUsize {
            NonZeroUsize::new(FRAME).unwrap()
        }

        fn score(&mut self, _frames: &[f32]) -> Result<Vec<f32>, VadError> {
            match self.0.pop_front() {
                Some(None) => Err(VadError::Detector("scripted".into())),
                Some(Some(score)) => Ok(vec![score]),
                None => Ok(vec![0.0]),
            }
        }

        fn reset(&mut self) {}
    }

    /// Three frames of pre-roll and two of tail.
    fn gate(script: &[Option<f32>], onset: usize) -> SpeechGate {
        let detector = Scripted(script.iter().copied().collect());
        let mut gate = SpeechGate::new(Box::new(detector), Smoothing::BATCH);
        gate.pre_roll_frames = 3;
        gate.tail_frames = 2;
        gate.onset_frames = onset;
        gate
    }

    /// Pushes frames filled with 1, 2, 3... and returns the numbers let through at each push.
    fn run(gate: &mut SpeechGate, count: u8) -> Vec<Vec<u8>> {
        (1..=count)
            .map(|n| {
                let frame = [f32::from(n); FRAME];
                let kept = gate.push(&frame).unwrap_or_default();
                kept.chunks(FRAME).map(|frame| frame[0] as u8).collect()
            })
            .collect()
    }

    #[test]
    fn durations_become_whole_frames_rounded_up() {
        let count =
            |ms, frame| whole_frames(Duration::from_millis(ms), NonZeroUsize::new(frame).unwrap());
        assert_eq!([450, 1650, 60].map(|ms| count(ms, 512)), [15, 52, 2]);
        assert_eq!([450, 1650, 60].map(|ms| count(ms, 256)), [29, 104, 4]);
    }

    #[test]
    fn speech_starts_after_the_onset_and_brings_its_pre_roll() {
        let script = [NOISE, NOISE, NOISE, VOICE, VOICE, VOICE];
        let kept = run(&mut gate(&script, 2), 6);
        assert_eq!(
            kept,
            [vec![], vec![], vec![], vec![], vec![2, 3, 4, 5], vec![6]]
        );
    }

    #[test]
    fn a_click_shorter_than_the_onset_is_not_speech() {
        let script = [VOICE, NOISE, VOICE, NOISE];
        assert!(run(&mut gate(&script, 2), 4).concat().is_empty());
    }

    #[test]
    fn the_tail_bridges_a_short_pause_and_ends_in_a_long_one() {
        let script = [
            VOICE, NOISE, NOISE, VOICE, NOISE, NOISE, NOISE, NOISE, VOICE,
        ];
        let kept = run(&mut gate(&script, 1), 9);
        // Frames 7 and 8 come back as the pre-roll of 9, and nothing is let through twice.
        assert_eq!(kept.concat(), [1, 2, 3, 4, 5, 6, 7, 8, 9]);
        assert!(kept[6].is_empty() && kept[7].is_empty());
        assert_eq!(kept[8], [7, 8, 9]);
    }

    #[test]
    fn a_score_at_the_threshold_is_noise() {
        let script = [Some(Smoothing::BATCH.threshold)];
        assert!(run(&mut gate(&script, 1), 1).concat().is_empty());
    }

    #[test]
    fn a_failing_detector_loses_and_repeats_no_audio() {
        let script = [NOISE, BROKEN, BROKEN, VOICE];
        let mut gate = gate(&script, 1);
        let kept = run(&mut gate, 4);
        assert_eq!(kept, [vec![], vec![1, 2], vec![3], vec![4]]);
        assert!(matches!(gate.failure(), Some(VadError::Detector(_))));
    }

    #[test]
    fn a_frame_of_the_wrong_size_goes_through_and_is_reported() {
        let mut gate = gate(&[], 1);
        assert_eq!(gate.push(&[0.5; 3]), Some(&[0.5; 3][..]));
        assert!(matches!(
            gate.failure(),
            Some(VadError::FrameSize {
                expected: FRAME,
                got: 3
            })
        ));
    }

    #[test]
    fn restarting_forgets_the_last_recording() {
        let mut gate = gate(&[VOICE, BROKEN, NOISE], 1);
        run(&mut gate, 2);
        gate.restart(Smoothing::STREAMING);
        assert!(gate.failure().is_none());
        assert_eq!(gate.push(&[0.0; FRAME]), None);
        assert_eq!(gate.tail_report().withheld_frames, 1);
    }

    #[test]
    fn the_report_shows_a_last_word_that_never_became_speech() {
        let mut gate = gate(&[NOISE, VOICE], 2);
        run(&mut gate, 2);
        assert_eq!(
            gate.tail_report(),
            TailReport {
                withheld_frames: 2,
                withheld_voiced_frames: 1,
                in_speech: false,
                onset_frames: 1,
                tail_frames: 0,
            }
        );
    }

    #[test]
    fn the_report_counts_only_what_came_after_the_speech() {
        let mut gate = gate(&[VOICE, VOICE, NOISE, NOISE, NOISE, NOISE], 2);
        run(&mut gate, 6);
        let report = gate.tail_report();
        assert_eq!(report.withheld_frames, 2);
        assert_eq!(report.withheld_voiced_frames, 0);
    }
}
