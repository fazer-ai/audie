use std::collections::VecDeque;

/// A place in the reading: `sample` samples of `segment` come before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Cursor {
    pub segment: usize,
    pub sample: u64,
}

/// Why a segment took no more sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PushError {
    /// The person stopped it, or the player is gone. Nothing more will be played.
    #[error("the playback was stopped")]
    Stopped,
    #[error("the rate is zero, or not the one the segment started with")]
    InvalidRate,
}

/// What [`Queue::read`] found.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Read {
    Samples {
        rate: u32,
    },
    /// The segment has nothing after this, and there is another or there may be.
    SegmentOver,
    /// More may come.
    NotYet,
    AllOver,
}

/// The sound of a reading that was not heard yet, at the rates it was made in.
#[derive(Default)]
pub(super) struct Queue {
    segments: VecDeque<Segment>,
    /// Index of the first of `segments`. Those before it were heard.
    first: usize,
    ended: bool,
}

#[derive(Default)]
struct Segment {
    /// Zero until the first sound.
    rate: u32,
    pcm: VecDeque<f32>,
    /// Samples heard and thrown away, which came before `pcm`.
    released: u64,
    closed: bool,
}

impl Segment {
    fn len(&self) -> u64 {
        self.released + self.pcm.len() as u64
    }

    /// Samples over which a segment fades in and out, 5 ms. Each one is made on its own, and where
    /// two of them meet, or one meets silence, there would be a click.
    fn edge(&self) -> u64 {
        u64::from(self.rate / 200)
    }

    /// The end of an open segment waits, since it may turn out to be the part that fades.
    fn readable(&self) -> u64 {
        if self.closed {
            self.len()
        } else {
            self.len().saturating_sub(self.edge())
        }
    }

    fn gain(&self, sample: u64) -> f32 {
        let edge = self.edge() + 1;
        let to_end = if self.closed {
            self.len() - sample
        } else {
            edge
        };
        (sample + 1).min(to_end).min(edge) as f32 / edge as f32
    }
}

impl Queue {
    /// Starts a segment and returns its index.
    pub(super) fn begin(&mut self) -> usize {
        self.segments.push_back(Segment::default());
        self.first + self.segments.len() - 1
    }

    /// Adds sound to the last segment.
    pub(super) fn push(&mut self, pcm: &[f32], rate: u32) -> Result<(), PushError> {
        let Some(segment) = self.segments.back_mut() else {
            return Ok(());
        };
        if segment.rate == 0 {
            segment.rate = rate;
        }
        if rate == 0 || segment.rate != rate {
            return Err(PushError::InvalidRate);
        }
        segment.pcm.extend(pcm);
        Ok(())
    }

    pub(super) fn close_segment(&mut self) {
        if let Some(segment) = self.segments.back_mut() {
            segment.closed = true;
        }
    }

    pub(super) fn end(&mut self) {
        self.ended = true;
    }

    /// Seconds of sound that were not heard.
    pub(super) fn waiting_secs(&self) -> f64 {
        self.segments
            .iter()
            .filter(|segment| segment.rate > 0)
            .map(|segment| segment.pcm.len() as f64 / f64::from(segment.rate))
            .sum()
    }

    /// Whether the sound before the end of some segment is all here.
    pub(super) fn has_whole_segment(&self) -> bool {
        self.segments
            .iter()
            .any(|segment| segment.closed && !segment.pcm.is_empty())
    }

    /// Whether nothing comes after `at`.
    pub(super) fn is_over(&self, at: Cursor) -> bool {
        self.ended
            && self.segments.iter().enumerate().all(|(i, segment)| {
                match (self.first + i).cmp(&at.segment) {
                    std::cmp::Ordering::Less => true,
                    std::cmp::Ordering::Equal => segment.len() <= at.sample,
                    std::cmp::Ordering::Greater => segment.pcm.is_empty(),
                }
            })
    }

    /// Adds up to `max` samples from `at` to `out`.
    pub(super) fn read(&self, at: Cursor, max: usize, out: &mut Vec<f32>) -> Read {
        let Some(segment) = at
            .segment
            .checked_sub(self.first)
            .and_then(|i| self.segments.get(i))
        else {
            return if self.ended {
                Read::AllOver
            } else {
                Read::NotYet
            };
        };
        let end = segment.readable().min(at.sample + max as u64);
        if end <= at.sample {
            return if segment.closed {
                Read::SegmentOver
            } else {
                Read::NotYet
            };
        }
        let start = at.sample.max(segment.released);
        let kept = (start - segment.released) as usize..(end - segment.released) as usize;
        out.extend(
            segment
                .pcm
                .range(kept)
                .zip(start..)
                .map(|(value, sample)| value * segment.gain(sample)),
        );
        Read::Samples { rate: segment.rate }
    }

    /// Throws away what comes before `heard`.
    pub(super) fn release(&mut self, heard: Cursor) {
        while self.first < heard.segment && self.segments.pop_front().is_some() {
            self.first += 1;
        }
        if self.first == heard.segment
            && let Some(segment) = self.segments.front_mut()
        {
            let done = heard.sample.saturating_sub(segment.released) as usize;
            let done = done.min(segment.pcm.len());
            segment.pcm.drain(..done);
            segment.released += done as u64;
        }
    }
}
