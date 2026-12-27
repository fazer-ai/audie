use std::collections::VecDeque;
use std::time::{Duration, Instant};

use rtrb::Consumer;

use super::queue::Cursor;
use super::render::Block;

/// A stretch of a segment as it went to the device.
struct Run {
    /// The first frame of the stream that holds it.
    frame: u64,
    at: Cursor,
    rate: u32,
    /// The frame and the sample where the segment ends, once known.
    end: Option<(u64, u64)>,
}

/// What has left the speaker.
#[derive(Default)]
pub(super) struct Heard {
    stream: Option<Stream>,
    /// Where the stream before this one was left, None when nothing was heard yet.
    origin: Option<Cursor>,
}

struct Stream {
    rate: u32,
    reports: Consumer<Block>,
    /// Given to the device and not heard to the end, in order.
    blocks: VecDeque<Block>,
    runs: VecDeque<Run>,
    /// Frames heard.
    frames: u64,
}

impl Heard {
    /// Follows a stream that starts where the last one was left.
    pub(super) fn follow(&mut self, rate: u32, reports: Consumer<Block>) {
        self.stream = Some(Stream {
            rate,
            reports,
            blocks: VecDeque::new(),
            runs: VecDeque::new(),
            frames: 0,
        });
    }

    /// The stream is gone, with whatever it was given and did not play until `now`.
    pub(super) fn leave(&mut self, now: Instant) {
        self.advance(now);
        self.origin = self.cursor();
        self.stream = None;
    }

    /// The segment at `at` goes to the device from `frame` on.
    pub(super) fn begin_run(&mut self, frame: u64, at: Cursor, rate: u32) {
        if let Some(stream) = &mut self.stream {
            stream.runs.push_back(Run {
                frame,
                at,
                rate,
                end: None,
            });
        }
    }

    /// The last run ends before `frame`, with `sample` samples in its segment.
    pub(super) fn end_run(&mut self, frame: u64, sample: u64) {
        if let Some(run) = self.stream.as_mut().and_then(|s| s.runs.back_mut()) {
            run.end = Some((frame, sample));
        }
    }

    pub(super) fn advance(&mut self, now: Instant) {
        let Some(stream) = &mut self.stream else {
            return;
        };
        while let Ok(block) = stream.reports.pop() {
            stream.blocks.push_back(block);
        }
        while let Some(block) = stream.blocks.front() {
            let Some(since) = now.checked_duration_since(block.heard_at) else {
                break;
            };
            let played = frames_in(since, stream.rate).min(block.frames);
            stream.frames = stream.frames.max(block.first + played);
            if played < block.frames {
                break;
            }
            stream.blocks.pop_front();
        }
        while stream
            .runs
            .get(1)
            .is_some_and(|next| next.frame < stream.frames)
        {
            stream.runs.pop_front();
        }
    }

    /// Where the reading is, None before the first sound. The end of a segment holds until the next
    /// one is heard.
    pub(super) fn cursor(&self) -> Option<Cursor> {
        let Some(stream) = &self.stream else {
            return self.origin;
        };
        let Some(run) = stream.runs.front().filter(|run| run.frame < stream.frames) else {
            return self.origin;
        };
        let sample = match run.end {
            Some((frame, sample)) if stream.frames >= frame => sample,
            end => {
                let samples =
                    (stream.frames - run.frame) * u64::from(run.rate) / u64::from(stream.rate);
                let sample = run.at.sample + samples;
                end.map_or(sample, |(_, last)| sample.min(last))
            }
        };
        Some(Cursor {
            segment: run.at.segment,
            sample,
        })
    }

    /// Whether something given to the device is still to be heard.
    pub(super) fn is_sounding(&self) -> bool {
        self.stream
            .as_ref()
            .is_some_and(|stream| !stream.blocks.is_empty())
    }
}

fn frames_in(time: Duration, rate: u32) -> u64 {
    let frames = time.as_nanos() * u128::from(rate) / 1_000_000_000;
    u64::try_from(frames).unwrap_or(u64::MAX)
}
