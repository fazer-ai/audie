//! Builds the [`ChunkTimeline`] of one chunk while it is synthesized.
//!
//! The read loop creates a builder per chunk, tells it where each part
//! sent to the engine lands in the chunk's audio ([`ChunkTimelineBuilder::on_part`]),
//! hands it the words the engine reports and the audio lengths, and takes a
//! [`ChunkTimelineBuilder::snapshot`] whenever it emits a revision. The last
//! one is [`ChunkTimelineBuilder::finish`].
//!
//! A word goes from the engine's text back to the display text in the
//! steps of section 3 of the spec: part to run, run's spoken text to the
//! chunk's text by [`SpokenRun::map`], chunk's text to the display text by
//! [`ChunkText::to_display`], plus the restart offset, in UTF-16. Words
//! that land on the same stretch of the display text become one block.

use std::collections::BTreeMap;
use std::ops::Range;

use super::estimate::{self, ReadPace};
use super::{
    ChunkText, ChunkTimeline, FallbackReason, Granularity, OffsetMap, ReadPlan, SpokenRun,
    TimedSpan, TimingSource, Utf16Index,
};
use crate::language::{Lang, Segment};
use crate::model_families::EngineWord;

/// Which chunk of which read a timeline belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChunkIds {
    pub read_id: u64,
    pub document_id: u64,
    pub segment: u32,
    /// Global index of the chunk in the read.
    pub chunk: u32,
}

/// The chunk of a [`ReadPlan`] the builder works on.
#[derive(Debug, Clone, Copy)]
pub struct PlanChunk<'a> {
    pub plan: &'a ReadPlan,
    /// Index of `plan.display`, built once per plan.
    pub display_utf16: &'a Utf16Index,
    /// Index of the chunk in `plan.chunks`.
    pub index: usize,
    pub ids: ChunkIds,
    /// UTF-16 offset of `plan.display` in the segment's display text: 0, or
    /// the clicked word on a restart. Added to every text position.
    pub spoken_from: u32,
}

/// What the preprocessing made of the chunk: the runs the engine speaks
/// (`PreparedChunk.segments`), how each maps back (`PreparedChunk.spoken`)
/// and whether the LLM rewrote the text (`PreparedChunk.rewritten`).
#[derive(Debug, Clone, Copy)]
pub struct PreparedSpeech<'a> {
    pub runs: &'a [Segment],
    pub spoken: &'a [SpokenRun],
    pub rewritten: bool,
}

impl<'a> From<&'a crate::preprocess::pipeline::PreparedChunk> for PreparedSpeech<'a> {
    fn from(chunk: &'a crate::preprocess::pipeline::PreparedChunk) -> Self {
        Self {
            runs: &chunk.segments,
            spoken: &chunk.spoken,
            rewritten: chunk.rewritten,
        }
    }
}

/// Where a part's audio lands after `join_parts` cut its edge silence and
/// crossfaded it: time `t` of the part (at its rate) is
/// `dst_start + (t - src_trim)` of the joined audio, limited to
/// `[dst_start, dst_start + len]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartPlacement {
    pub dst_start: u64,
    pub src_trim: u64,
    pub len: u64,
}

/// One call to the engine.
#[derive(Debug, Clone)]
struct Part {
    /// Indices of the runs it reads, in order. Its text is their spoken
    /// texts joined.
    runs: Range<usize>,
    /// Where its sample 0 (or the joined audio's, with a placement) is in
    /// the chunk, at the read's rate.
    base: u64,
    /// Rate of its audio. 0 when unknown (the words carry theirs).
    rate: u32,
    placement: Option<PartPlacement>,
    /// Audio delivered for it, at `rate`.
    audio_len: u64,
    words: Vec<EngineWord>,
}

/// A run the engine speaks.
#[derive(Debug, Clone)]
struct Run {
    text: String,
    lang: Lang,
    /// Bytes in the chunk's text.
    source: Range<usize>,
    /// Spoken text back to `source`, when valid.
    map: Option<OffsetMap>,
}

/// A spoken word with its estimate weight and its place in the display.
#[derive(Debug, Clone)]
struct Word {
    run: usize,
    weight: f32,
    pause_after: f32,
    /// Bytes in the chunk's slice of the display text.
    display: Range<usize>,
}

/// A sentence the chunk speaks.
#[derive(Debug, Clone)]
struct Sentence {
    /// Its part inside the chunk, in bytes of the chunk's display slice.
    local: Range<usize>,
    /// The whole sentence, in UTF-16 of the segment.
    text_start: u32,
    text_end: u32,
}

/// A timed stretch of the display slice, before it becomes a [`TimedSpan`].
#[derive(Debug, Clone, PartialEq)]
struct Block {
    display: Range<usize>,
    start: u64,
    end: Option<u64>,
}

/// Builds the timeline of one chunk.
#[derive(Debug, Clone)]
pub struct ChunkTimelineBuilder {
    ids: ChunkIds,
    read_rate: u32,
    rewritten: bool,
    /// The chunk's text (C).
    text: String,
    /// The chunk's slice of the display text.
    display: String,
    to_display: Option<OffsetMap>,
    /// UTF-16 position of the slice's start in the segment.
    base_u16: u32,
    local_utf16: Utf16Index,
    sentences: Vec<Sentence>,
    runs: Vec<Run>,
    words: Vec<Word>,
    /// Language for weighing the chunk's own text.
    lang: Lang,
    parts: BTreeMap<usize, Part>,
    current: Option<usize>,
    /// Audio delivered for the chunk, at the read's rate.
    audio_len: u64,
    pace: ReadPace,
    revision: u32,
}

impl ChunkTimelineBuilder {
    pub fn new(plan_chunk: PlanChunk<'_>, prepared: PreparedSpeech<'_>, read_rate: u32) -> Self {
        let plan = plan_chunk.plan;
        let empty = ChunkText {
            text: String::new(),
            display: 0..0,
            to_display: OffsetMap::identity(0),
        };
        let chunk = plan.chunks.get(plan_chunk.index).unwrap_or(&empty);
        let display_range = clamp_range(&chunk.display, &plan.display);
        let display = plan.display[display_range.clone()].to_string();
        let to_display = (chunk.to_display.src_len() == display.len()
            && chunk.to_display.dst_len() == chunk.text.len())
        .then(|| chunk.to_display.clone());
        let index = plan_chunk.display_utf16;
        let base_u16 = index.to_u16(display_range.start) + plan_chunk.spoken_from;
        let sentences = plan
            .sentences
            .iter()
            .filter(|s| s.start < display_range.end && display_range.start < s.end)
            .map(|s| Sentence {
                local: s.start.max(display_range.start) - display_range.start
                    ..s.end.min(display_range.end) - display_range.start,
                text_start: index.to_u16(s.start) + plan_chunk.spoken_from,
                text_end: index.to_u16(s.end) + plan_chunk.spoken_from,
            })
            .collect();
        let runs: Vec<Run> = prepared
            .runs
            .iter()
            .enumerate()
            .map(|(i, seg)| {
                let spoken = prepared.spoken.get(i);
                let source = spoken.map_or(0..chunk.text.len(), |s| s.source.clone());
                let map = spoken
                    .and_then(|s| s.map.clone())
                    .filter(|m| m.src_len() == source.len() && m.dst_len() == seg.text.len());
                Run {
                    text: seg.text.clone(),
                    lang: seg.lang,
                    source,
                    map,
                }
            })
            .collect();
        let lang = runs.first().map_or(Lang::EnUs, |r| r.lang);
        let mut builder = Self {
            ids: plan_chunk.ids,
            read_rate: read_rate.max(1),
            rewritten: prepared.rewritten,
            text: chunk.text.clone(),
            local_utf16: Utf16Index::new(&display),
            display,
            to_display,
            base_u16,
            sentences,
            runs,
            words: Vec::new(),
            lang,
            parts: BTreeMap::new(),
            current: None,
            audio_len: 0,
            pace: ReadPace::new(1.0, read_rate.max(1)),
            revision: 0,
        };
        builder.words = builder.spoken_words();
        builder
    }

    /// Starts from the pace the read learned in its earlier chunks.
    pub fn with_pace(mut self, pace: ReadPace) -> Self {
        self.pace = pace;
        self
    }

    /// The read's pace, with this chunk added once it finished.
    pub fn pace(&self) -> ReadPace {
        self.pace
    }

    /// A part is about to be synthesized: it reads `runs` (indices into the
    /// prepared runs) and its sample 0 lands at `base_samples` of the chunk,
    /// at the read's rate. Its audio comes at `rate`. The words and audio
    /// lengths that follow belong to it.
    pub fn on_part(&mut self, part_index: usize, runs: Range<usize>, base_samples: u64, rate: u32) {
        let runs = runs.start.min(self.runs.len())..runs.end.min(self.runs.len());
        self.parts.insert(
            part_index,
            Part {
                runs,
                base: base_samples,
                rate,
                placement: None,
                audio_len: 0,
                words: Vec::new(),
            },
        );
        self.current = Some(part_index);
    }

    /// A part went through `join_parts`: its times move by `placement`, and
    /// `base_samples` (given to [`Self::on_part`]) is where the joined audio
    /// starts.
    pub fn place_part(&mut self, part_index: usize, placement: PartPlacement) {
        if let Some(part) = self.parts.get_mut(&part_index) {
            part.placement = Some(placement);
        }
    }

    /// A word the engine reported for the current part.
    pub fn on_word(&mut self, word: EngineWord) {
        self.current_part().words.push(word);
    }

    /// `len` more samples of audio at `rate` were delivered for the current
    /// part.
    pub fn on_audio_len(&mut self, len: u64, rate: u32) {
        let read_rate = self.read_rate;
        let part = self.current_part();
        let part_rate = if part.rate == 0 { rate } else { part.rate };
        part.rate = part_rate;
        part.audio_len += rescale(len, rate, part_rate);
        self.audio_len += rescale(len, rate, read_rate);
    }

    /// The timeline with what is known now: engine words when every part
    /// reported them, an estimate otherwise. Each call is a new revision.
    pub fn snapshot(&mut self) -> ChunkTimeline {
        let span = 0..self.delivered_len().max(self.expected_len());
        let timeline = self.build(span, None, &[]);
        self.revision += 1;
        timeline
    }

    /// The final timeline. `samples` is the chunk's audio at the read's
    /// rate: the estimate is spread over its audible stretch. Without it,
    /// over all the audio delivered.
    pub fn finish(&mut self, samples: Option<&[f32]>) -> ChunkTimeline {
        let len = samples.map_or_else(|| self.delivered_len(), |s| s.len() as u64);
        let audible = samples.and_then(|s| estimate::useful_range(s, self.read_rate));
        let span = audible
            .clone()
            .map_or(0..len, |r| r.start as u64..r.end as u64);
        if len > 0 && !self.rewritten {
            let weight = estimate::total_weight(&self.weights());
            self.pace.observe(weight, span.end - span.start);
        }
        // Without an audible stretch, the whole chunk would read as one
        // silence: the plain estimate stays.
        let silences: Vec<Range<u64>> = match samples {
            Some(s) if estimate::FIT_PAUSES_TO_SILENCES && audible.is_some() => {
                estimate::silences(s, self.read_rate, span.start as usize..span.end as usize)
                    .into_iter()
                    .map(|r| r.start as u64..r.end as u64)
                    .collect()
            }
            _ => Vec::new(),
        };
        let timeline = self.build(span, Some(len), &silences);
        self.revision += 1;
        timeline
    }

    /// Where the delivered audio ends in the chunk: the furthest end of a
    /// part, after its base, rate and placement.
    fn delivered_len(&self) -> u64 {
        self.parts
            .values()
            .filter(|p| p.audio_len > 0)
            .map(|p| self.part_time(p, p.audio_len, p.rate.max(1)))
            .max()
            .unwrap_or(self.audio_len)
    }

    fn current_part(&mut self) -> &mut Part {
        let index = match self.current {
            Some(i) => i,
            None => {
                // No part announced: the whole chunk is one call.
                self.on_part(0, 0..self.runs.len(), 0, 0);
                0
            }
        };
        self.parts.get_mut(&index).expect("current part exists")
    }

    /// Length the chunk is expected to last, from the read's pace.
    fn expected_len(&self) -> u64 {
        let weight = if self.rewritten || self.words.is_empty() {
            estimate::total_weight(&self.text_weights())
        } else {
            estimate::total_weight(&self.weights())
        };
        self.pace.expected_samples(weight)
    }

    fn weights(&self) -> Vec<(f32, f32)> {
        self.words
            .iter()
            .map(|w| (w.weight, w.pause_after))
            .collect()
    }

    /// Weights of the chunk's own text in each sentence, for a chunk
    /// without words.
    fn text_weights(&self) -> Vec<(f32, f32)> {
        self.sentences
            .iter()
            .map(|s| {
                let text = match &self.to_display {
                    Some(map) => {
                        let r = clamp_range(&map.map_forward(s.local.clone()), &self.text);
                        &self.text[r]
                    }
                    None => &self.display[s.local.clone()],
                };
                let words = estimate::spoken_words(text, self.lang);
                let weights: Vec<(f32, f32)> =
                    words.iter().map(|w| (w.weight, w.pause_after)).collect();
                (estimate::total_weight(&weights) as f32, 0.0)
            })
            .collect()
    }

    /// The spoken words of every run, mapped to the display slice, with a
    /// paragraph pause where the display has a line break between two.
    fn spoken_words(&self) -> Vec<Word> {
        if self.rewritten {
            return Vec::new();
        }
        let mut words: Vec<Word> = Vec::new();
        for (i, run) in self.runs.iter().enumerate() {
            for w in estimate::spoken_words(&run.text, run.lang) {
                let display = self.run_to_display(i, w.range.clone());
                words.push(Word {
                    run: i,
                    weight: w.weight,
                    pause_after: w.pause_after,
                    display,
                });
            }
        }
        for i in 0..words.len().saturating_sub(1) {
            let (a, b) = (words[i].display.end, words[i + 1].display.start);
            if a < b && self.display[a..b].contains('\n') {
                words[i].pause_after = words[i].pause_after.max(estimate::PAUSE_PARAGRAPH);
            }
        }
        words
    }

    /// A range of a run's spoken text in the display slice.
    fn run_to_display(&self, run: usize, local: Range<usize>) -> Range<usize> {
        let run = &self.runs[run];
        let in_text = match &run.map {
            Some(map) => {
                let back = map.map_back(local);
                run.source.start + back.start..run.source.start + back.end
            }
            None => run.source.clone(),
        };
        let in_text = clamp_range(&in_text, &self.text);
        match &self.to_display {
            Some(map) => clamp_range(&map.map_back(in_text), &self.display),
            None => 0..self.display.len(),
        }
    }

    /// A range of a part's text in the display slice: the runs it touches.
    fn part_to_display(&self, part: &Part, range: &Range<usize>) -> Option<Range<usize>> {
        let mut at = 0usize;
        let mut hull: Option<Range<usize>> = None;
        for i in part.runs.clone() {
            let len = self.runs[i].text.len();
            let run = at..at + len;
            at += len;
            let start = range.start.max(run.start);
            let end = range.end.min(run.end);
            let touches = start < end || (range.is_empty() && run.contains(&range.start));
            if !touches {
                continue;
            }
            let d = self.run_to_display(i, start - run.start..end.max(start) - run.start);
            hull = Some(match hull {
                Some(h) => h.start.min(d.start)..h.end.max(d.end),
                None => d,
            });
        }
        hull
    }

    /// A time of a part at `rate`, in samples of the chunk at the read's
    /// rate.
    fn part_time(&self, part: &Part, t: u64, rate: u32) -> u64 {
        let part_rate = if part.rate == 0 { rate } else { part.rate };
        let t = rescale(t, rate, part_rate);
        let t = match part.placement {
            Some(p) => p.dst_start + t.saturating_sub(p.src_trim).min(p.len),
            None => t,
        };
        part.base + rescale(t, part_rate, self.read_rate)
    }

    /// The engine's words, when every part that speaks a word reported
    /// some, in the chunk's order.
    /// A part's audio end closes its last open word only once the part is
    /// over: another part started after it, or the chunk is `finished`.
    fn engine_blocks(&self, finished: bool) -> Option<Vec<Block>> {
        if self.parts.values().all(|p| p.words.is_empty()) {
            return None;
        }
        let complete = self.words.iter().all(|w| {
            self.parts
                .values()
                .any(|p| p.runs.contains(&w.run) && !p.words.is_empty())
        });
        if !complete {
            return None;
        }
        // Each word with the end of its part's audio, when known.
        let mut timed: Vec<(Block, Option<u64>)> = Vec::new();
        for (index, part) in &self.parts {
            let over = finished || self.current != Some(*index);
            let part_end = (over && part.audio_len > 0)
                .then(|| self.part_time(part, part.audio_len, part.rate.max(1)));
            for w in &part.words {
                let Some(display) = self.part_to_display(part, &w.text) else {
                    continue;
                };
                let start = self.part_time(part, w.start, w.sample_rate);
                let end = w.end.map(|e| self.part_time(part, e, w.sample_rate));
                timed.push((
                    Block {
                        display,
                        start,
                        end,
                    },
                    part_end,
                ));
            }
        }
        // An open word ends where the next starts, or with its part's audio.
        let starts: Vec<u64> = timed.iter().map(|(b, _)| b.start).collect();
        let blocks = timed
            .into_iter()
            .enumerate()
            .map(|(i, (mut block, part_end))| {
                let end = block.end.or_else(|| match (starts.get(i + 1), part_end) {
                    (Some(&n), Some(p)) => Some(n.min(p)),
                    (n, p) => n.copied().or(p),
                });
                block.end = end.map(|e| e.max(block.start));
                block
            })
            .collect();
        Some(blocks)
    }

    /// The estimate, spread over `span`, its pauses on `silences` when the
    /// audio is known.
    fn estimated_blocks(&self, span: Range<u64>, silences: &[Range<u64>]) -> Vec<Block> {
        let max_shift = estimate::SILENCE_MAX_SHIFT_MS as u64 * self.read_rate as u64 / 1000;
        let times = estimate::distribute_fitted(&self.weights(), span, silences, max_shift);
        self.words
            .iter()
            .zip(times)
            .map(|(w, t)| Block {
                display: w.display.clone(),
                start: t.start,
                end: Some(t.end),
            })
            .collect()
    }

    fn build(&self, span: Range<u64>, len: Option<u64>, silences: &[Range<u64>]) -> ChunkTimeline {
        let fallback = if self.rewritten {
            Some(FallbackReason::LlmRewrite)
        } else if self.words.is_empty() {
            Some(FallbackReason::NoText)
        } else if self.runs.iter().all(|r| r.map.is_none()) || self.to_display.is_none() {
            Some(FallbackReason::MapMismatch)
        } else {
            None
        };
        let (words, sentences) = match fallback {
            Some(_) => (Vec::new(), self.proportional_sentences(span)),
            None => {
                let (blocks, source) = match self.engine_blocks(len.is_some()) {
                    Some(blocks) => (blocks, TimingSource::Engine),
                    None => (
                        self.estimated_blocks(span, silences),
                        TimingSource::Estimated,
                    ),
                };
                let blocks = merge_blocks(blocks);
                let sentences = self.sentences_of(&blocks, source);
                let words = blocks
                    .iter()
                    .map(|b| self.span(&b.display, b.start, b.end, source, Granularity::Word))
                    .collect();
                (words, sentences)
            }
        };
        ChunkTimeline {
            read_id: self.ids.read_id,
            document_id: self.ids.document_id,
            segment: self.ids.segment,
            chunk: self.ids.chunk,
            revision: self.revision,
            sample_rate: self.read_rate,
            start: 0,
            end: len,
            text_start: self.base_u16,
            text_end: self.u16(self.display.len()),
            sentences,
            words,
            fallback,
        }
    }

    fn u16(&self, local: usize) -> u32 {
        self.base_u16 + self.local_utf16.to_u16(local)
    }

    fn span(
        &self,
        display: &Range<usize>,
        start: u64,
        end: Option<u64>,
        source: TimingSource,
        granularity: Granularity,
    ) -> TimedSpan {
        TimedSpan {
            text_start: self.u16(display.start),
            text_end: self.u16(display.end),
            start,
            end,
            source,
            granularity,
        }
    }

    /// Each sentence gets the time of the blocks that start in it.
    fn sentences_of(&self, blocks: &[Block], source: TimingSource) -> Vec<TimedSpan> {
        let mut out: Vec<TimedSpan> = Vec::new();
        for s in &self.sentences {
            let inside: Vec<&Block> = blocks
                .iter()
                .filter(|b| {
                    s.local.contains(&b.display.start)
                        || (b.display.start == s.local.end && s.local.is_empty())
                })
                .collect();
            let (Some(first), Some(last)) = (inside.first(), inside.last()) else {
                continue;
            };
            out.push(TimedSpan {
                text_start: s.text_start,
                text_end: s.text_end,
                start: first.start,
                end: last.end,
                source,
                granularity: Granularity::Sentence,
            });
        }
        out
    }

    /// Sentences of a chunk without words: the span shared by the weight of
    /// the chunk's own text in each.
    fn proportional_sentences(&self, span: Range<u64>) -> Vec<TimedSpan> {
        let mut weights = self.text_weights();
        if weights.iter().all(|w| w.0 <= 0.0) {
            weights.iter_mut().for_each(|w| w.0 = 1.0);
        }
        let open = span.is_empty();
        let times = estimate::distribute(&weights, span);
        let n = self.sentences.len();
        self.sentences
            .iter()
            .zip(times)
            .enumerate()
            .map(|(i, (s, t))| TimedSpan {
                text_start: s.text_start,
                text_end: s.text_end,
                start: t.start,
                end: if open && i + 1 == n {
                    None
                } else {
                    Some(t.end)
                },
                source: TimingSource::Estimated,
                granularity: Granularity::Sentence,
            })
            .collect()
    }
}

/// Merges the words that land on the same stretch of the display into one
/// block, from the first one's start to the last one's end, and keeps the
/// blocks in order without overlap. A word with no display text of its
/// own (an insertion) joins the block before it, or the one after.
fn merge_blocks(words: Vec<Block>) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    let mut pending: Option<u64> = None;
    for mut w in words {
        if let Some(last) = out.last_mut() {
            if w.display.is_empty() || w.display.start < last.display.end {
                last.display =
                    last.display.start.min(w.display.start)..last.display.end.max(w.display.end);
                last.end = match (last.end, w.end) {
                    (Some(a), Some(b)) => Some(a.max(b)),
                    _ => None,
                };
                continue;
            }
            let floor = last.end.unwrap_or(last.start);
            if last.end.is_none() {
                last.end = Some(w.start.max(last.start));
            }
            w.start = w.start.max(floor);
            w.end = w.end.map(|e| e.max(w.start));
        } else if w.display.is_empty() {
            pending = Some(pending.map_or(w.start, |p| p.min(w.start)));
            continue;
        }
        if let Some(p) = pending.take() {
            w.start = w.start.min(p);
        }
        out.push(w);
    }
    out
}

fn rescale(t: u64, from: u32, to: u32) -> u64 {
    if from == to || from == 0 || to == 0 {
        t
    } else {
        ((t as u128 * to as u128 + from as u128 / 2) / from as u128) as u64
    }
}

/// `range` inside `text`, on character boundaries.
fn clamp_range(range: &Range<usize>, text: &str) -> Range<usize> {
    let mut start = range.start.min(text.len());
    let mut end = range.end.min(text.len()).max(start);
    while !text.is_char_boundary(start) {
        start -= 1;
    }
    while !text.is_char_boundary(end) {
        end += 1;
    }
    start..end
}

#[cfg(test)]
#[path = "builder_tests.rs"]
mod tests;
