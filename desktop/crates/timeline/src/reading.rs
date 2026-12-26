//! What a read tells the UI while it runs: its text, its position and its end.
//! The timing of the text is in [`crate::ChunkTimeline`].

use std::fmt;

use serde::{Deserialize, Serialize};

use audie_user_text::Redacted;

/// What the player is doing with a read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackState {
    Playing,
    Paused,
    /// Waiting for audio the engine has not produced yet.
    Starved,
    Ended,
}

/// Playback position of a read. Emitted as [`ReadingProgress::EVENT`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadingProgress {
    pub read_id: u64,
    /// Value of `played` when emitted.
    pub played: u64,
    pub sample_rate: u32,
    pub state: PlaybackState,
    /// Estimated output latency, in samples of the read (0 when unknown).
    pub latency_samples: u32,
}

impl ReadingProgress {
    /// Name of the event that carries it to the UI.
    pub const EVENT: &'static str = "reading-progress";
}

/// The display text of one segment of a read. Emitted as [`ReadingSegment::EVENT`].
#[derive(Clone, PartialEq, Serialize, Deserialize)]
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

impl ReadingSegment {
    /// Name of the event that carries it to the UI.
    pub const EVENT: &'static str = "reading-segment";
}

impl fmt::Debug for ReadingSegment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReadingSegment")
            .field("read_id", &self.read_id)
            .field("document_id", &self.document_id)
            .field("segment", &self.segment)
            .field("display_text", &Redacted(&self.display_text))
            .field("spoken_from", &self.spoken_from)
            .field("word_highlight", &self.word_highlight)
            .finish()
    }
}

/// Why a read ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadingEndReason {
    Finished,
    Stopped,
    Error,
    /// Another read took its place.
    Superseded,
}

/// A read ended. Emitted as [`ReadingEnded::EVENT`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadingEnded {
    pub read_id: u64,
    pub reason: ReadingEndReason,
}

impl ReadingEnded {
    /// Name of the event that carries it to the UI.
    pub const EVENT: &'static str = "reading-ended";
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ChunkTimeline;

    #[test]
    fn enums_use_snake_case() {
        assert_eq!(
            serde_json::to_value(PlaybackState::Starved).unwrap(),
            "starved"
        );
        assert_eq!(
            serde_json::to_value(ReadingEndReason::Superseded).unwrap(),
            "superseded"
        );
    }

    #[test]
    fn events_have_the_names_the_ui_listens_to() {
        assert_eq!(ReadingSegment::EVENT, "reading-segment");
        assert_eq!(ChunkTimeline::EVENT, "reading-chunk");
        assert_eq!(ReadingProgress::EVENT, "reading-progress");
        assert_eq!(ReadingEnded::EVENT, "reading-ended");
    }

    #[test]
    fn a_segment_serializes_its_text_but_does_not_print_it() {
        let segment = ReadingSegment {
            read_id: 1,
            document_id: 1,
            segment: 0,
            display_text: "segredo".into(),
            spoken_from: 0,
            word_highlight: true,
        };
        let expected = serde_json::json!({
            "read_id": 1,
            "document_id": 1,
            "segment": 0,
            "display_text": "segredo",
            "spoken_from": 0,
            "word_highlight": true
        });
        assert_eq!(serde_json::to_value(&segment).unwrap(), expected);
        assert!(!format!("{segment:?}").contains("segredo"));
    }
}
