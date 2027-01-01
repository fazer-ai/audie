//! Which part of the text each sound belongs to.

use std::ops::Range;

use audie_speech::WordMark;
use audie_text::timing::{ChunkTimelineBuilder, PartPlacement};
use audie_timeline::{
    ChunkTimeline, EngineWord, HISTORY_TIMELINE_VERSION, HistoryTimeline, TimedSpan,
};

/// The rate all the times of a reading are kept in, whatever each engine makes.
pub(super) const TRACK_RATE: u32 = 24_000;

/// What is being spoken, in UTF-16 units of the display text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spoken {
    /// None when only the sentence is known.
    pub word: Option<Range<u32>>,
    pub sentence: Option<Range<u32>>,
}

/// The timelines of a reading. The thread of the voice writes while the one of the highlight reads.
#[derive(Default)]
pub(super) struct Track {
    chunks: Vec<Chunk>,
    /// One per segment of the player, in the same order.
    parts: Vec<Part>,
}

/// The moment of a reading that is being heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Moment {
    chunk: usize,
    /// In the chunk.
    at: u64,
    /// From the start of the reading.
    pub(super) played: u64,
}

struct Chunk {
    /// Where it starts in the reading.
    start: u64,
    /// None once the chunk is over and `timeline` is final.
    builder: Option<ChunkTimelineBuilder>,
    timeline: Option<ChunkTimeline>,
    /// Of sound, once it is over.
    length: u64,
    /// The sound so far, to find its pauses.
    sound: Vec<f32>,
    parts: usize,
}

struct Part {
    chunk: usize,
    /// Where it starts in the chunk.
    base: u64,
    rate: u32,
}

impl Track {
    pub(super) fn begin_chunk(&mut self, builder: ChunkTimelineBuilder) {
        let start = self
            .chunks
            .last()
            .map_or(0, |last| last.start + last.length);
        self.chunks.push(Chunk {
            start,
            length: 0,
            builder: Some(builder),
            timeline: None,
            sound: Vec::new(),
            parts: 0,
        });
    }

    /// The next segment of the player speaks `run` of the last chunk.
    pub(super) fn begin_part(&mut self, run: usize) {
        let Some(at) = self.chunks.len().checked_sub(1) else {
            return;
        };
        let chunk = &mut self.chunks[at];
        let base = chunk.sound.len() as u64;
        if let Some(builder) = &mut chunk.builder {
            builder.on_part(chunk.parts, run..run + 1, base, 0);
        }
        chunk.parts += 1;
        self.parts.push(Part {
            chunk: at,
            base,
            rate: 0,
        });
    }

    /// The engine made `made` samples and `played` of them go to the player, after `cut` in all were
    /// taken from the start of the part.
    pub(super) fn sound(&mut self, made: usize, played: &[f32], total: u64, cut: u64, rate: u32) {
        let (Some(chunk), Some(part)) = (self.chunks.last_mut(), self.parts.last_mut()) else {
            return;
        };
        part.rate = rate;
        // Only for finding pauses, so the nearest sample will do.
        let wanted = usize::try_from(rescale(total, rate, TRACK_RATE)).unwrap_or(usize::MAX);
        let have = chunk.sound.len() - usize::try_from(part.base).unwrap_or_default();
        let before = total - played.len() as u64;
        for at in have..wanted {
            let source = rescale(at as u64, TRACK_RATE, rate).saturating_sub(before);
            let nearest = usize::try_from(source).unwrap_or_default();
            chunk.sound.push(
                played
                    .get(nearest)
                    .or(played.last())
                    .copied()
                    .unwrap_or(0.0),
            );
        }
        if let Some(builder) = &mut chunk.builder {
            builder.on_audio_len(made as u64, rate);
            builder.place_part(
                chunk.parts - 1,
                PartPlacement {
                    dst_start: 0,
                    src_trim: cut,
                    len: total,
                },
            );
        }
        chunk.timeline = None;
    }

    pub(super) fn word(&mut self, mark: &WordMark, rate: u32) {
        let Some(chunk) = self.chunks.last_mut() else {
            return;
        };
        if let Some(builder) = &mut chunk.builder {
            builder.on_word(EngineWord {
                text: mark.text.clone(),
                start: mark.samples.start,
                end: Some(mark.samples.end),
                sample_rate: rate,
            });
        }
        chunk.timeline = None;
    }

    /// The last chunk is whole. Returns its builder, for the pace of the next one.
    pub(super) fn end_chunk(&mut self) -> Option<ChunkTimelineBuilder> {
        let chunk = self.chunks.last_mut()?;
        let mut builder = chunk.builder.take()?;
        let sound = std::mem::take(&mut chunk.sound);
        chunk.length = sound.len() as u64;
        chunk.timeline = Some(placed(builder.finish(Some(&sound)), chunk.start));
        Some(builder)
    }

    /// What a place of the player is of the reading.
    pub(super) fn moment(&self, segment: usize, sample: u64) -> Option<Moment> {
        let part = self.parts.get(segment)?;
        let at = part.base + rescale(sample, part.rate, TRACK_RATE);
        Some(Moment {
            chunk: part.chunk,
            at,
            played: self.chunks[part.chunk].start + at,
        })
    }

    /// The timeline of the chunk of a moment, as it is known now. It grows a revision when more is
    /// known.
    pub(super) fn timeline(&mut self, moment: Moment) -> Option<&ChunkTimeline> {
        self.chunks[moment.chunk].timeline()
    }

    /// Everything known so far, to follow the sound again later. `display` is the text of the reading.
    pub(super) fn history(&mut self, display: String) -> HistoryTimeline {
        let chunks = self.chunks.iter_mut();
        HistoryTimeline {
            version: HISTORY_TIMELINE_VERSION,
            display_text: display,
            sample_rate: TRACK_RATE,
            chunks: chunks
                .filter_map(|chunk| chunk.timeline().cloned())
                .collect(),
        }
    }

    /// What is spoken at a moment.
    pub(super) fn spoken(&mut self, moment: Moment) -> Option<Spoken> {
        let timeline = self.timeline(moment)?;
        let word = last_started(&timeline.words, moment.at);
        let mut sentence = last_started(&timeline.sentences, moment.at);
        // A table is one sentence over many parts, and with no word the part is what says where it is.
        if word.is_none()
            && let Some(whole) = &mut sentence
        {
            let part = whole.start.max(timeline.text_start)..whole.end.min(timeline.text_end);
            if !part.is_empty() {
                *whole = part;
            }
        }
        Some(Spoken { word, sentence })
    }
}

impl Chunk {
    fn timeline(&mut self) -> Option<&ChunkTimeline> {
        if self.timeline.is_none() {
            let snapshot = self.builder.as_mut()?.snapshot();
            self.timeline = Some(placed(snapshot, self.start));
        }
        self.timeline.as_ref()
    }
}

/// The builder counts from the start of the chunk.
fn placed(timeline: ChunkTimeline, start: u64) -> ChunkTimeline {
    ChunkTimeline {
        start,
        end: timeline.end.map(|end| start + end),
        ..timeline
    }
}

/// A word stays until the next one starts: a mark that blinks in every pause is hard to follow.
fn last_started(spans: &[TimedSpan], at: u64) -> Option<Range<u32>> {
    let after = spans.partition_point(|span| span.start <= at);
    let span = spans.get(after.checked_sub(1)?)?;
    Some(span.text_start..span.text_end)
}

pub(super) fn rescale(samples: u64, from: u32, to: u32) -> u64 {
    if from == 0 {
        return 0;
    }
    samples * u64::from(to) / u64::from(from)
}
