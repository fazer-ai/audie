//! Long recordings, cut at pauses into chunks of about 30 seconds.
//!
//! Most models get worse past 30 to 40 seconds of audio in one run. Cutting while the person still
//! speaks also leaves only the last chunk to decode when they stop.
//!
//! Every length here is in samples, never in detector frames, so the rules are the same for any
//! detector. `segments` finds the speech, `plan` chooses where to cut between it, and
//! [`Chunker`] holds the audio and decides when a cut can no longer change.

use std::num::NonZeroUsize;

use crate::vad::{SpeechDetector, VadError, score_frames};

mod plan;
mod quiet;
mod segments;
#[cfg(test)]
mod tests;

pub use quiet::QuietCutter;

use plan::{LOOKAHEAD, MAX_CHUNK, cut_candidates, plan_cuts};
use segments::speech_segments;

/// Loads a detector that has scored nothing yet.
pub type LoadDetector = Box<dyn FnMut() -> Result<Box<dyn SpeechDetector>, VadError> + Send>;

enum Scoring {
    /// No audio had to be scored yet.
    NotLoaded(LoadDetector),
    Loaded {
        detector: Box<dyn SpeechDetector>,
        frame: NonZeroUsize,
    },
    /// Nothing more is cut.
    Failed(VadError),
}

/// Audio scored so far, and the frame size it was scored with.
struct Scored {
    samples: usize,
    frame: NonZeroUsize,
}

/// Cuts a recording into chunks as it arrives and hands each one back once its cut is certain.
///
/// A clip pushed all at once is cut exactly as it is live. The detector is only loaded when there
/// is something to cut, so audio of 40 seconds or less never needs it.
///
/// If the detector fails, nothing more is cut and the rest comes out as one chunk: cuts only make
/// the decoding better, and no audio is lost without them.
pub struct Chunker {
    scoring: Scoring,
    /// Audio from `start` on. What came before is already in a chunk.
    pending: Vec<f32>,
    /// One speech probability per frame, from the beginning of the recording.
    scores: Vec<f32>,
    start: usize,
    len: usize,
}

/// The end of a recording, from [`Chunker::finish`].
pub struct LastChunks {
    /// The remaining audio, in order.
    pub chunks: Vec<Vec<f32>>,
    /// Why cutting stopped, if the detector failed at any point.
    pub failure: Option<VadError>,
}

impl Chunker {
    /// A chunker for one recording.
    #[must_use]
    pub fn new(load_detector: LoadDetector) -> Self {
        Self {
            scoring: Scoring::NotLoaded(load_detector),
            pending: Vec::new(),
            scores: Vec::new(),
            start: 0,
            len: 0,
        }
    }

    /// Samples pushed so far, in a chunk or not. Compare it with the whole recording before
    /// trusting the chunks.
    #[must_use]
    pub fn samples(&self) -> usize {
        self.len
    }

    /// Why cutting stopped, if the detector failed.
    #[must_use]
    pub fn failure(&self) -> Option<&VadError> {
        match &self.scoring {
            Scoring::Failed(error) => Some(error),
            Scoring::NotLoaded(_) | Scoring::Loaded { .. } => None,
        }
    }

    /// Adds audio and returns the chunks whose cuts it made certain, in order. A whole clip given
    /// as a `Vec` is moved in, not copied.
    #[must_use = "the chunks returned here are not returned again"]
    pub fn push(&mut self, pcm: impl Into<Vec<f32>>) -> Vec<Vec<f32>> {
        let pcm = pcm.into();
        self.len += pcm.len();
        if self.pending.is_empty() {
            self.pending = pcm;
        } else {
            self.pending.extend_from_slice(&pcm);
        }

        let mut chunks = Vec::new();
        if self.len - self.start <= MAX_CHUNK + LOOKAHEAD {
            return chunks;
        }
        // A partial frame at the end waits for the rest of it.
        let Some(scored) = self.score(false) else {
            return chunks;
        };
        let segments = speech_segments(&self.scores, scored.frame.get(), scored.samples);
        // The middle of a pause that is still open moves as it grows: wait for speech.
        if segments.last().map(|segment| segment.end) != Some(scored.samples) {
            return chunks;
        }
        let candidates = cut_candidates(&segments, scored.samples);
        for cut in plan_cuts(&candidates, scored.samples, self.start) {
            // Past this point more audio could still change the plan.
            if scored.samples - self.start <= MAX_CHUNK + LOOKAHEAD {
                break;
            }
            chunks.push(self.take_until(cut));
        }
        chunks
    }

    /// Cuts what is left.
    #[must_use = "the last chunks hold the end of the recording"]
    pub fn finish(mut self) -> LastChunks {
        let mut chunks = Vec::new();
        if self.len - self.start > MAX_CHUNK
            && let Some(scored) = self.score(true)
        {
            let segments = speech_segments(&self.scores, scored.frame.get(), self.len);
            let candidates = cut_candidates(&segments, self.len);
            for cut in plan_cuts(&candidates, self.len, self.start) {
                chunks.push(self.take_until(cut));
            }
        }
        if !self.pending.is_empty() {
            chunks.push(self.pending);
        }
        LastChunks {
            chunks,
            failure: match self.scoring {
                Scoring::Failed(error) => Some(error),
                Scoring::NotLoaded(_) | Scoring::Loaded { .. } => None,
            },
        }
    }

    /// Scores what was not scored yet: whole frames, and with `pad_last` the partial last one too.
    /// `None` once the detector has failed.
    fn score(&mut self, pad_last: bool) -> Option<Scored> {
        match self.try_score(pad_last) {
            Ok(scored) => scored,
            Err(error) => {
                self.scoring = Scoring::Failed(error);
                None
            }
        }
    }

    fn try_score(&mut self, pad_last: bool) -> Result<Option<Scored>, VadError> {
        // Nothing is cut before the first score, so a detector loaded now still starts at the
        // first sample, as it has to.
        if let Scoring::NotLoaded(load) = &mut self.scoring {
            let detector = load()?;
            let frame = detector.frame_samples();
            self.scoring = Scoring::Loaded { detector, frame };
        }
        let Scoring::Loaded { detector, frame } = &mut self.scoring else {
            return Ok(None);
        };
        let frame = *frame;

        let before = self.scores.len() * frame.get();
        let whole = (self.len - before) / frame * frame.get();
        // Cuts only fall in scored audio, so what is not scored yet is all pending.
        let unscored = &self.pending[before - self.start..];
        if whole > 0 {
            self.scores
                .extend(score_frames(detector.as_mut(), &unscored[..whole])?);
        }
        let mut samples = before + whole;
        if pad_last && self.len > samples {
            let mut last = unscored[whole..].to_vec();
            last.resize(frame.get(), 0.0);
            self.scores.extend(score_frames(detector.as_mut(), &last)?);
            samples = self.len;
        }
        Ok(Some(Scored { samples, frame }))
    }

    fn take_until(&mut self, cut: usize) -> Vec<f32> {
        let chunk = self.pending.drain(..cut - self.start).collect();
        self.start = cut;
        chunk
    }
}
