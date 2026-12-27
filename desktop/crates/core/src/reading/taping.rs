//! Hands the sound of a reading to its [`Tape`], in step with the [`Track`].

use std::sync::{Arc, Mutex};

use audie_audio::{AudioError, Resampler};
use audie_timeline::HistoryTimeline;

use super::lock;
use super::track::{TRACK_RATE, Track, rescale};

/// Takes the sound of a reading while it is made, to be heard again later. It is called on the thread
/// that reads, so it never waits.
pub trait Tape: Send {
    /// One channel at [`TAPE_RATE`].
    fn push(&mut self, pcm: &[f32]);
    /// Nothing more comes. `timeline` may go on after the sound when the reading was cut short.
    fn finish(self: Box<Self>, timeline: HistoryTimeline);
}

/// The rate of the sound of a [`Tape`], and of its timeline.
pub const TAPE_RATE: u32 = TRACK_RATE;

/// Finishes the tape when dropped, so a reading that is stopped or fails keeps what it had made.
pub(super) struct Taping {
    tape: Option<Box<dyn Tape>>,
    track: Arc<Mutex<Track>>,
    display: String,
    /// The voices do not all speak at the same rate.
    part: Option<Part>,
}

struct Part {
    rate: u32,
    resampler: Resampler,
    /// Samples given to the tape.
    given: u64,
}

impl Taping {
    pub(super) fn new(
        tape: Option<Box<dyn Tape>>,
        track: Arc<Mutex<Track>>,
        display: &str,
    ) -> Self {
        Self {
            tape,
            track,
            display: display.to_owned(),
            part: None,
        }
    }

    pub(super) fn push(&mut self, sound: &[f32], rate: u32) {
        if self.tape.is_some() && !sound.is_empty() {
            let pushed = self.try_push(sound, rate);
            self.end_on_error(pushed);
        }
    }

    /// `played` is how much sound the part had. The tape gets exactly what the track counts for it, or
    /// the words of a long text would slip.
    pub(super) fn end_part(&mut self, played: u64) {
        if let Some(part) = self.part.take() {
            let ended = self.try_end(part, played);
            self.end_on_error(ended);
        }
    }

    fn try_push(&mut self, sound: &[f32], rate: u32) -> Result<(), AudioError> {
        let part = match &mut self.part {
            Some(part) => part,
            none => none.insert(Part {
                rate,
                resampler: Resampler::new(rate, TAPE_RATE)?,
                given: 0,
            }),
        };
        let mut ready = Vec::new();
        part.resampler.push(sound, &mut ready)?;
        part.given += ready.len() as u64;
        self.give(&ready);
        Ok(())
    }

    fn try_end(&mut self, part: Part, played: u64) -> Result<(), AudioError> {
        let mut rest = Vec::new();
        part.resampler.finish(&mut rest)?;
        let wanted = rescale(played, part.rate, TAPE_RATE).saturating_sub(part.given);
        rest.resize(usize::try_from(wanted).unwrap_or_default(), 0.0);
        self.give(&rest);
        Ok(())
    }

    fn give(&mut self, sound: &[f32]) {
        if let Some(tape) = &mut self.tape {
            tape.push(sound);
        }
    }

    fn end_on_error(&mut self, result: Result<(), AudioError>) {
        if let Err(error) = result {
            tracing::error!(%error, "the rest of a reading is not kept");
            self.finish();
        }
    }

    fn finish(&mut self) {
        if let Some(tape) = self.tape.take() {
            let display = std::mem::take(&mut self.display);
            let timeline = lock(&self.track).history(display);
            tape.finish(timeline);
        }
    }
}

impl Drop for Taping {
    fn drop(&mut self) {
        self.finish();
    }
}
