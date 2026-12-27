//! The timeline kept next to a read's audio in the history.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::ChunkTimeline;
use audie_user_text::Redacted;

/// Version of [`HistoryTimeline`] this build writes and reads.
pub const HISTORY_TIMELINE_VERSION: u32 = 1;

/// File next to a history WAV (`<name>.timeline.json`). A reader that finds
/// a `version` above [`HISTORY_TIMELINE_VERSION`] ignores the file.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoryTimeline {
    pub version: u32,
    pub display_text: String,
    pub sample_rate: u32,
    pub chunks: Vec<ChunkTimeline>,
}

impl HistoryTimeline {
    /// Drops what is said after `end`, in samples, for a sound that stops there.
    pub fn cut(&mut self, end: u64) {
        self.chunks.retain(|chunk| chunk.start < end);
        for chunk in &mut self.chunks {
            let length = end - chunk.start;
            for spans in [&mut chunk.sentences, &mut chunk.words] {
                spans.retain(|span| span.start < length);
                for span in spans {
                    span.end = span.end.map(|at| at.min(length));
                }
            }
            chunk.end = Some(chunk.end.map_or(end, |at| at.min(end)));
        }
    }
}

impl fmt::Debug for HistoryTimeline {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HistoryTimeline")
            .field("version", &self.version)
            .field("display_text", &Redacted(&self.display_text))
            .field("sample_rate", &self.sample_rate)
            .field("chunks", &self.chunks)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chunk::tests::sample_timeline;

    #[test]
    fn a_cut_leaves_only_what_was_said_before_it() {
        let later = ChunkTimeline {
            start: 60_000,
            ..sample_timeline()
        };
        let mut history = HistoryTimeline {
            version: HISTORY_TIMELINE_VERSION,
            display_text: String::new(),
            sample_rate: 24_000,
            chunks: vec![sample_timeline(), later],
        };
        // The first chunk starts at 48000, and its words at 2400 and 7200 of it.
        history.cut(53_000);
        let [chunk] = history.chunks.as_slice() else {
            panic!("{history:?}");
        };
        assert_eq!(chunk.end, Some(53_000));
        assert_eq!(chunk.words.len(), 1);
        assert_eq!(chunk.words[0].end, Some(5_000));
        assert_eq!(chunk.sentences.len(), 1);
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
        assert!(!format!("{history:?}").contains("mundo"));
    }
}
