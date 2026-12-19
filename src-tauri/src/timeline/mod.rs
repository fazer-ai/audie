//! Reading timeline: which part of the display text is spoken when.
//!
//! The contract the speech highlight is built on. Times are samples of the
//! read's stream at the read's rate (the domain of the player's `played`
//! counter). Text positions are UTF-8 bytes inside Rust and UTF-16 code
//! units in everything that leaves the process (events, the history file),
//! converted by [`Utf16Index`].

pub mod align;
pub mod builder;
pub mod estimate;
pub mod offset_map;
pub mod utf16;

use std::ops::Range;

use serde::{Deserialize, Serialize};
use specta::Type;

pub use offset_map::{Edit, MapError, OffsetMap};
pub use utf16::Utf16Index;

/// Where a span's time came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum TimingSource {
    Estimated,
    Engine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum Granularity {
    Sentence,
    Word,
}

/// Why a chunk has no words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum FallbackReason {
    LlmRewrite,
    MapMismatch,
    NoText,
}

/// A stretch of the display text with the time it is spoken.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct TimedSpan {
    /// Start and end in the segment's display text, in UTF-16 units.
    pub text_start: u32,
    pub text_end: u32,
    /// Samples from the chunk's sample 0, at the read's rate.
    pub start: u64,
    /// None: until the end of the chunk ([`ChunkTimeline::end`]).
    pub end: Option<u64>,
    pub source: TimingSource,
    pub granularity: Granularity,
}

/// Timeline of one chunk of a read. Emitted as `reading-chunk`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct ChunkTimeline {
    pub read_id: u64,
    /// The document shown: the original read, even after a restart by click.
    pub document_id: u64,
    /// 0 for the initial text, then one per continuation.
    pub segment: u32,
    /// Global index of the chunk in the read (chunk base plus index).
    pub chunk: u32,
    /// Grows when a better source arrives. The frontend replaces the
    /// previous revision.
    pub revision: u32,
    pub sample_rate: u32,
    /// Sample of the read's stream where the chunk's sample 0 is
    /// (`ChunkAudio::Started`). In the history file, relative to the WAV.
    pub start: u64,
    /// End of the chunk in the same domain (`ChunkAudio::Finished`), None
    /// while audio is still arriving.
    pub end: Option<u64>,
    pub text_start: u32,
    pub text_end: u32,
    /// Sentences the chunk speaks. The text is the whole sentence, even when
    /// it spans several chunks.
    pub sentences: Vec<TimedSpan>,
    /// Words or atomic blocks ("2026", "14h30"), in order, without
    /// overlap. Empty with a fallback.
    pub words: Vec<TimedSpan>,
    pub fallback: Option<FallbackReason>,
}

// The derive would name the event after the type ("chunk-timeline").
impl tauri_specta::Event for ChunkTimeline {
    const NAME: &'static str = "reading-chunk";
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackState {
    Playing,
    Paused,
    Starved,
    Ended,
}

/// Playback position of a read. Emitted as `reading-progress`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type, tauri_specta::Event)]
pub struct ReadingProgress {
    pub read_id: u64,
    /// Value of `played` when emitted.
    pub played: u64,
    pub sample_rate: u32,
    pub state: PlaybackState,
    /// Estimated output latency, in samples of the read (0 when unknown).
    pub latency_samples: u32,
}

/// The display text of one segment of a read. Emitted as `reading-segment`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type, tauri_specta::Event)]
pub struct ReadingSegment {
    pub read_id: u64,
    pub document_id: u64,
    pub segment: u32,
    /// The segment's whole display text.
    pub display_text: String,
    /// Where the part spoken by this read starts (UTF-16): 0, or the clicked
    /// word on a restart.
    pub spoken_from: u32,
    pub word_highlight: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ReadingEndReason {
    Finished,
    Stopped,
    Error,
    Superseded,
}

/// A read ended. Emitted as `reading-ended`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type, tauri_specta::Event)]
pub struct ReadingEnded {
    pub read_id: u64,
    pub reason: ReadingEndReason,
}

/// Version of [`HistoryTimeline`] this build writes and reads.
pub const HISTORY_TIMELINE_VERSION: u32 = 1;

/// File next to a history WAV (`<name>.timeline.json`). A reader that finds
/// a `version` above [`HISTORY_TIMELINE_VERSION`] ignores the file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct HistoryTimeline {
    pub version: u32,
    pub display_text: String,
    pub sample_rate: u32,
    pub chunks: Vec<ChunkTimeline>,
}

/// A chunk with its place in the display text.
#[derive(Debug, Clone, PartialEq)]
pub struct ChunkText {
    /// The chunk's text in the chunker's text, as today.
    pub text: String,
    /// Bytes in the display text.
    pub display: Range<usize>,
    /// From `text` to the slice of the display text (only collapsed
    /// whitespace differs).
    pub to_display: OffsetMap,
}

/// The plan of one text: its chunks and sentences.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadPlan {
    pub display: String,
    pub chunks: Vec<ChunkText>,
    /// Sentences in bytes of the display text, in order.
    pub sentences: Vec<Range<usize>>,
}

/// What the engine speaks of one language run, and how to get back to the
/// chunk's text.
#[derive(Debug, Clone, PartialEq)]
pub struct SpokenRun {
    /// Bytes in the chunk's text after the LLM (the text the rules got).
    pub source: Range<usize>,
    /// From the run's spoken text back to `source`. None when it could not
    /// be mapped.
    pub map: Option<OffsetMap>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri_specta::Event;

    fn sample_timeline() -> ChunkTimeline {
        ChunkTimeline {
            read_id: 7,
            document_id: 5,
            segment: 1,
            chunk: 3,
            revision: 2,
            sample_rate: 24000,
            start: 48000,
            end: None,
            text_start: 10,
            text_end: 24,
            sentences: vec![TimedSpan {
                text_start: 10,
                text_end: 24,
                start: 0,
                end: None,
                source: TimingSource::Estimated,
                granularity: Granularity::Sentence,
            }],
            words: vec![
                TimedSpan {
                    text_start: 10,
                    text_end: 12,
                    start: 2400,
                    end: Some(7200),
                    source: TimingSource::Engine,
                    granularity: Granularity::Word,
                },
                TimedSpan {
                    text_start: 13,
                    text_end: 17,
                    start: 7200,
                    end: None,
                    source: TimingSource::Engine,
                    granularity: Granularity::Word,
                },
            ],
            fallback: Some(FallbackReason::LlmRewrite),
        }
    }

    #[test]
    fn chunk_timeline_serializes_to_the_wire_format() {
        let json = serde_json::to_value(sample_timeline()).unwrap();
        let expected = serde_json::json!({
            "read_id": 7,
            "document_id": 5,
            "segment": 1,
            "chunk": 3,
            "revision": 2,
            "sample_rate": 24000,
            "start": 48000,
            "end": null,
            "text_start": 10,
            "text_end": 24,
            "sentences": [
                {"text_start": 10, "text_end": 24, "start": 0, "end": null, "source": "estimated", "granularity": "sentence"}
            ],
            "words": [
                {"text_start": 10, "text_end": 12, "start": 2400, "end": 7200, "source": "engine", "granularity": "word"},
                {"text_start": 13, "text_end": 17, "start": 7200, "end": null, "source": "engine", "granularity": "word"}
            ],
            "fallback": "llm_rewrite"
        });
        assert_eq!(json, expected);
        let back: ChunkTimeline = serde_json::from_value(expected).unwrap();
        assert_eq!(back, sample_timeline());
    }

    #[test]
    fn enums_use_snake_case() {
        let json = |v: serde_json::Value| v.as_str().unwrap().to_string();
        let to = |v| json(serde_json::to_value(v).unwrap());
        assert_eq!(to(FallbackReason::MapMismatch), "map_mismatch");
        assert_eq!(to(FallbackReason::NoText), "no_text");
        assert_eq!(
            json(serde_json::to_value(PlaybackState::Starved).unwrap()),
            "starved"
        );
        assert_eq!(
            json(serde_json::to_value(ReadingEndReason::Superseded).unwrap()),
            "superseded"
        );
        assert_eq!(
            json(serde_json::to_value(TimingSource::Engine).unwrap()),
            "engine"
        );
        assert_eq!(
            json(serde_json::to_value(Granularity::Word).unwrap()),
            "word"
        );
    }

    #[test]
    fn history_timeline_round_trips() {
        let history = HistoryTimeline {
            version: HISTORY_TIMELINE_VERSION,
            display_text: "Olá, mundo.".into(),
            sample_rate: 24000,
            chunks: vec![sample_timeline()],
        };
        let json = serde_json::to_string(&history).unwrap();
        assert!(json.starts_with("{\"version\":1,"));
        let back: HistoryTimeline = serde_json::from_str(&json).unwrap();
        assert_eq!(back, history);
    }

    #[test]
    fn events_have_the_spec_names() {
        assert_eq!(ReadingSegment::NAME, "reading-segment");
        assert_eq!(ChunkTimeline::NAME, "reading-chunk");
        assert_eq!(ReadingProgress::NAME, "reading-progress");
        assert_eq!(ReadingEnded::NAME, "reading-ended");
    }
}
