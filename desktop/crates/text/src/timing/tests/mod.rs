mod engine_words;
mod estimated;
mod mapping;

use super::*;
use crate::language::{Lang, ReadLanguages, Segment};
use crate::speech::{ChunkPreparer, SpeechRules};
use audie_timeline::{
    ChunkText, ChunkTimeline, Edit, EngineWord, FallbackReason, Granularity, OffsetMap, ReadPlan,
    SpokenRun, TimedSpan, TimingSource, Utf16Index,
};

/// A plan with a single chunk covering the whole display text, which has
/// no collapsed whitespace, and the given sentences.
fn plan(display: &str, sentences: &[&str]) -> ReadPlan {
    let mut at = 0;
    let sentences = sentences
        .iter()
        .map(|s| {
            let start = at + display[at..].find(s).expect("sentence in the display");
            at = start + s.len();
            start..at
        })
        .collect();
    ReadPlan {
        display: display.to_string(),
        chunks: vec![ChunkText {
            text: display.to_string(),
            display: 0..display.len(),
            to_display: OffsetMap::identity(display.len()),
        }],
        sentences,
    }
}

/// A run spoken as written.
fn as_written(text: &str, lang: Lang, at: usize) -> (Segment, SpokenRun) {
    (
        Segment {
            text: text.to_string(),
            lang,
        },
        SpokenRun {
            source: at..at + text.len(),
            map: Some(OffsetMap::identity(text.len())),
        },
    )
}

/// A run whose spoken text replaces each `from` of `source` by `to`.
fn expanded(source: &str, lang: Lang, at: usize, swaps: &[(&str, &str)]) -> (Segment, SpokenRun) {
    let mut spoken = String::new();
    let mut edits = Vec::new();
    let mut src_at = 0;
    for (from, to) in swaps {
        let start = src_at + source[src_at..].find(from).expect("swap in the source");
        spoken.push_str(&source[src_at..start]);
        let dst_start = spoken.len();
        spoken.push_str(to);
        edits.push(Edit {
            src: start..start + from.len(),
            dst: dst_start..spoken.len(),
        });
        src_at = start + from.len();
    }
    spoken.push_str(&source[src_at..]);
    let map = OffsetMap::from_edits(source.len(), spoken.len(), edits).unwrap();
    assert!(map.verify(source, &spoken));
    (
        Segment { text: spoken, lang },
        SpokenRun {
            source: at..at + source.len(),
            map: Some(map),
        },
    )
}

struct Fixture {
    plan: ReadPlan,
    index: Utf16Index,
    runs: Vec<Segment>,
    spoken: Vec<SpokenRun>,
    rewritten: bool,
    spoken_from: u32,
}

impl Fixture {
    fn new(plan: ReadPlan, runs: Vec<(Segment, SpokenRun)>) -> Self {
        let index = Utf16Index::new(&plan.display);
        let (runs, spoken) = runs.into_iter().unzip();
        Self {
            plan,
            index,
            runs,
            spoken,
            rewritten: false,
            spoken_from: 0,
        }
    }

    fn builder(&self, read_rate: u32) -> ChunkTimelineBuilder {
        ChunkTimelineBuilder::new(
            PlanChunk {
                plan: &self.plan,
                display_utf16: &self.index,
                index: 0,
                ids: ChunkIds {
                    read_id: 3,
                    document_id: 2,
                    segment: 1,
                    chunk: 4,
                },
                spoken_from: self.spoken_from,
            },
            PreparedSpeech {
                runs: &self.runs,
                spoken: &self.spoken,
                rewritten: self.rewritten,
            },
            read_rate,
        )
    }

    /// The display text of each span.
    fn texts(&self, spans: &[TimedSpan]) -> Vec<String> {
        spans
            .iter()
            .map(|s| {
                let from = s.text_start - self.spoken_from;
                let to = s.text_end - self.spoken_from;
                self.plan.display[self.index.to_byte(from)..self.index.to_byte(to)].to_string()
            })
            .collect()
    }
}

fn times(spans: &[TimedSpan]) -> Vec<(u64, Option<u64>)> {
    spans.iter().map(|s| (s.start, s.end)).collect()
}

fn assert_well_formed(timeline: &ChunkTimeline) {
    for list in [&timeline.words, &timeline.sentences] {
        for s in list.iter() {
            if let Some(end) = s.end {
                assert!(s.start <= end, "{s:?}");
            }
        }
        for pair in list.windows(2) {
            let prev_end = pair[0].end.unwrap_or(pair[0].start);
            assert!(prev_end <= pair[1].start, "{pair:?}");
        }
    }
    for pair in timeline.words.windows(2) {
        assert!(pair[0].text_end <= pair[1].text_start, "{pair:?}");
    }
    let sources: Vec<_> = timeline.words.iter().map(|w| w.source).collect();
    assert!(sources.windows(2).all(|p| p[0] == p[1]), "{sources:?}");
}
