//! How a text is cut to be read, and how each piece leads back to the text on
//! screen. The text crate fills these types.

use std::fmt;
use std::ops::Range;

use crate::OffsetMap;
use audie_user_text::Redacted;

/// A chunk with its place in the display text.
#[derive(Clone, PartialEq)]
pub struct ChunkText {
    /// The chunk's text in the chunker's text.
    pub text: String,
    /// Bytes in the display text.
    pub display: Range<usize>,
    /// From `text` to the slice of the display text (only collapsed whitespace
    /// differs).
    pub to_display: OffsetMap,
}

impl fmt::Debug for ChunkText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChunkText")
            .field("text", &Redacted(&self.text))
            .field("display", &self.display)
            .field("to_display", &self.to_display)
            .finish()
    }
}

/// The plan of one text: its chunks and sentences.
#[derive(Clone, PartialEq)]
pub struct ReadPlan {
    pub display: String,
    pub chunks: Vec<ChunkText>,
    /// Sentences in bytes of the display text, in order.
    pub sentences: Vec<Range<usize>>,
}

impl fmt::Debug for ReadPlan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReadPlan")
            .field("display", &Redacted(&self.display))
            .field("chunks", &self.chunks)
            .field("sentences", &self.sentences)
            .finish()
    }
}

/// What the engine speaks of one language run, and how to get back to the
/// chunk's text.
#[derive(Debug, Clone, PartialEq)]
pub struct SpokenRun {
    /// Bytes in the chunk's text after the LLM (the text the rules got).
    pub source: Range<usize>,
    /// From the run's spoken text back to `source`. None when it could not be
    /// mapped.
    pub map: Option<OffsetMap>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_does_not_print_the_text() {
        let plan = ReadPlan {
            display: "segredo".into(),
            chunks: vec![ChunkText {
                text: "segredo".into(),
                display: 0..7,
                to_display: OffsetMap::identity(7),
            }],
            sentences: vec![],
        };
        let printed = format!("{plan:?}");
        assert!(!printed.contains("segredo"));
        assert_eq!(printed.matches("<7 bytes>").count(), 2);
    }
}
