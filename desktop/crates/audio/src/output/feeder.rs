use rtrb::Producer;

use super::heard::Heard;
use super::queue::{Cursor, Queue, Read};
use crate::AudioError;
use crate::resample::Resampler;

/// Samples read from the queue at a time.
const CHUNK: usize = 1024;

/// Keeps one stream supplied, starting anywhere in the reading.
pub(super) struct Feeder {
    next: Cursor,
    rate: u32,
    samples: Producer<f32>,
    /// Of the segment at `next`, None before its first sound.
    resampler: Option<Resampler>,
    /// Sound at the rate of the device that did not fit yet, from `written` on.
    ready: Vec<f32>,
    written: usize,
    /// Frames made so far, `ready` included.
    made: u64,
    chunk: Vec<f32>,
}

impl Feeder {
    pub(super) fn new(from: Cursor, rate: u32, samples: Producer<f32>) -> Self {
        Self {
            next: from,
            rate,
            samples,
            resampler: None,
            ready: Vec::new(),
            written: 0,
            made: 0,
            chunk: Vec::with_capacity(CHUNK),
        }
    }

    /// Gives the device as much as fits, or as there is.
    pub(super) fn fill(&mut self, queue: &Queue, heard: &mut Heard) -> Result<(), AudioError> {
        loop {
            let (_, left) = self.samples.push_partial_slice(&self.ready[self.written..]);
            self.written = self.ready.len() - left.len();
            if !left.is_empty() {
                return Ok(());
            }
            self.ready.clear();
            self.written = 0;
            if !self.make(queue, heard)? {
                return Ok(());
            }
            self.made += self.ready.len() as u64;
        }
    }

    /// Makes the next piece. False when there is nothing to make it from.
    fn make(&mut self, queue: &Queue, heard: &mut Heard) -> Result<bool, AudioError> {
        self.chunk.clear();
        match queue.read(self.next, CHUNK, &mut self.chunk) {
            Read::Samples { rate } => {
                let resampler = match &mut self.resampler {
                    Some(resampler) => resampler,
                    none => {
                        heard.begin_run(self.made, self.next, rate);
                        none.insert(Resampler::new(rate, self.rate)?)
                    }
                };
                resampler.push(&self.chunk, &mut self.ready)?;
                self.next.sample += self.chunk.len() as u64;
            }
            Read::SegmentOver => {
                if let Some(resampler) = self.resampler.take() {
                    resampler.finish(&mut self.ready)?;
                    heard.end_run(self.made + self.ready.len() as u64, self.next.sample);
                }
                self.next = Cursor {
                    segment: self.next.segment + 1,
                    sample: 0,
                };
            }
            Read::NotYet | Read::AllOver => return Ok(false),
        }
        Ok(true)
    }
}
