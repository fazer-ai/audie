//! The timeline of the chunk being synthesized: what the parts and the
//! engine say, fed to the chunk's [`ChunkTimelineBuilder`] with each part
//! placed after the audio already handed over in the chunk.

use std::cell::RefCell;
use std::ops::Range;
use std::time::{Duration, Instant};

use super::by_language::PartTimeline;
use crate::model_families::EngineWord;
use crate::timeline::builder::{ChunkTimelineBuilder, PartPlacement, PlanChunk, PreparedSpeech};
use crate::timeline::estimate::ReadPace;
use crate::timeline::ChunkTimeline;

/// Revisions between the first and the last of a chunk come at most this
/// often, and only when the engine reported words since the last one.
pub(super) const REVISION_INTERVAL: Duration = Duration::from_millis(250);

/// A call to the builder made before the read's rate was known (the
/// builder needs it), replayed once it is.
#[derive(Debug, Clone)]
enum Call {
    Part(usize, Range<usize>, u64),
    Place(usize, PartPlacement),
    Word(EngineWord),
    PartAudio(u64, u32),
}

/// The timeline of one chunk while it is synthesized.
pub(super) struct ChunkTrack<'a> {
    plan: PlanChunk<'a>,
    prepared: PreparedSpeech<'a>,
    /// What the read learned in its earlier chunks.
    pace: Option<ReadPace>,
    speed: f32,
    /// The read's rate: the rate of its first audio.
    read_rate: Option<u32>,
    builder: Option<ChunkTimelineBuilder>,
    pending: Vec<Call>,
    /// Audio handed over in the chunk, in runs of one rate: where the next
    /// part starts.
    delivered: Vec<(u32, u64)>,
    /// Engine words arrived since the last revision.
    fresh_words: bool,
    last_revision: Option<Instant>,
}

impl<'a> ChunkTrack<'a> {
    /// `read_rate` is `None` until the read's first audio, which sets it.
    pub(super) fn new(
        plan: PlanChunk<'a>,
        prepared: PreparedSpeech<'a>,
        read_rate: Option<u32>,
        pace: Option<ReadPace>,
        speed: f32,
    ) -> Self {
        let mut track = Self {
            plan,
            prepared,
            pace,
            speed,
            read_rate,
            builder: None,
            pending: Vec::new(),
            delivered: Vec::new(),
            fresh_words: false,
            last_revision: None,
        };
        if let Some(rate) = read_rate {
            track.ensure_builder(rate);
        }
        track
    }

    /// Creates the builder once the read's rate is known (the first audio
    /// of the read sets it), and replays what came before.
    fn ensure_builder(&mut self, rate: u32) {
        if self.builder.is_some() || rate == 0 {
            return;
        }
        let read_rate = *self.read_rate.get_or_insert(rate);
        let pace = self
            .pace
            .unwrap_or_else(|| ReadPace::new(self.speed, read_rate));
        self.builder =
            Some(ChunkTimelineBuilder::new(self.plan, self.prepared, read_rate).with_pace(pace));
        for call in std::mem::take(&mut self.pending) {
            self.apply(call);
        }
    }

    fn apply(&mut self, call: Call) {
        let Some(builder) = self.builder.as_mut() else {
            self.pending.push(call);
            return;
        };
        match call {
            Call::Part(index, runs, base) => builder.on_part(index, runs, base, 0),
            Call::Place(index, placement) => builder.place_part(index, placement),
            Call::Word(word) => builder.on_word(word),
            Call::PartAudio(len, rate) => builder.on_audio_len(len, rate),
        }
    }

    /// Where the audio handed over so far ends, at the read's rate: each
    /// run of one rate is resampled on its own (see `AudioPrep`), to
    /// `round(len * read_rate / rate)` samples.
    fn delivered_len(&self) -> u64 {
        let Some(read_rate) = self.read_rate else {
            return 0;
        };
        self.delivered
            .iter()
            .map(|&(rate, len)| rescale(len, rate, read_rate))
            .sum()
    }

    /// The first revision, or one with the engine's newest words: the
    /// timeline as known now. `None` before any audio.
    pub(super) fn snapshot(&mut self) -> Option<ChunkTimeline> {
        let timeline = self.builder.as_mut()?.snapshot();
        self.fresh_words = false;
        self.last_revision = Some(Instant::now());
        Some(timeline)
    }

    /// Whether a revision with the engine's newest words is due: the first
    /// one went out, words came since, and [`REVISION_INTERVAL`] passed.
    pub(super) fn revision_due(&self) -> bool {
        self.fresh_words
            && self
                .last_revision
                .is_some_and(|at| at.elapsed() >= REVISION_INTERVAL)
    }

    /// The last revision, estimated over `samples` (the chunk's audio at
    /// the read's rate), and the read's pace with this chunk learned.
    /// `None` when the chunk had no audio.
    pub(super) fn finish(&mut self, samples: &[f32]) -> Option<(ChunkTimeline, ReadPace)> {
        let builder = self.builder.as_mut()?;
        let timeline = builder.finish(Some(samples));
        Some((timeline, builder.pace()))
    }
}

/// Feeds a [`ChunkTrack`] shared with the read's audio callback.
pub(super) struct TrackFeed<'r, 'a>(pub(super) &'r RefCell<ChunkTrack<'a>>);

impl PartTimeline for TrackFeed<'_, '_> {
    fn on_part(&mut self, index: usize, runs: Range<usize>) {
        let mut track = self.0.borrow_mut();
        let base = track.delivered_len();
        track.apply(Call::Part(index, runs, base));
    }

    fn place_part(&mut self, index: usize, placement: PartPlacement) {
        self.0.borrow_mut().apply(Call::Place(index, placement));
    }

    fn on_word(&mut self, word: EngineWord) {
        let mut track = self.0.borrow_mut();
        track.fresh_words = true;
        track.apply(Call::Word(word));
    }

    fn on_part_audio(&mut self, len: u64, rate: u32) {
        let mut track = self.0.borrow_mut();
        track.ensure_builder(rate);
        track.apply(Call::PartAudio(len, rate));
    }

    fn on_delivered(&mut self, len: u64, rate: u32) {
        if len == 0 || rate == 0 {
            return;
        }
        let mut track = self.0.borrow_mut();
        track.ensure_builder(rate);
        match track.delivered.last_mut() {
            Some((last, total)) if *last == rate => *total += len,
            _ => track.delivered.push((rate, len)),
        }
    }
}

fn rescale(t: u64, from: u32, to: u32) -> u64 {
    if from == to || from == 0 || to == 0 {
        t
    } else {
        ((t as u128 * to as u128 + from as u128 / 2) / from as u128) as u64
    }
}
