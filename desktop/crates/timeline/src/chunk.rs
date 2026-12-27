//! When each sentence and word of one chunk of a read is spoken.

use serde::{Deserialize, Serialize};

/// Where a span's time came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimingSource {
    Estimated,
    Engine,
}

/// What a span covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Granularity {
    Sentence,
    Word,
}

/// Why a chunk has no words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FallbackReason {
    LlmRewrite,
    MapMismatch,
    NoText,
}

/// A stretch of the display text with the time it is spoken.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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

/// Timeline of one chunk of a read. Emitted as [`ChunkTimeline::EVENT`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    /// Sample of the read's stream where the chunk's sample 0 is. In the history
    /// file, relative to the WAV.
    pub start: u64,
    /// End of the chunk in the same domain, None while audio is still arriving.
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

impl ChunkTimeline {
    /// Name of the event that carries it to the UI.
    pub const EVENT: &'static str = "reading-chunk";
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn sample_timeline() -> ChunkTimeline {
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
        let to = |v| serde_json::to_value(v).unwrap();
        assert_eq!(to(FallbackReason::LlmRewrite), "llm_rewrite");
        assert_eq!(to(FallbackReason::MapMismatch), "map_mismatch");
        assert_eq!(to(FallbackReason::NoText), "no_text");
        assert_eq!(
            serde_json::to_value(TimingSource::Engine).unwrap(),
            "engine"
        );
        assert_eq!(serde_json::to_value(Granularity::Word).unwrap(), "word");
    }
}
