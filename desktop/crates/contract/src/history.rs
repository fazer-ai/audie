use serde::{Deserialize, Serialize};

/// Something that was read or dictated.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: String,
    pub kind: HistoryKind,
    /// The beginning of it, when it is long.
    pub text: String,
    pub truncated: bool,
    /// RFC 3339, in UTC.
    pub at: String,
    pub favorite: bool,
    pub has_audio: bool,
    /// Whether the text of a dictation is not what was heard.
    pub was_edited: bool,
    /// The name of the file it was transcribed from.
    pub file: Option<String>,
}

/// What it takes to follow an entry while it plays.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct HistoryTrack {
    /// The whole text.
    pub text: String,
    /// In order, and none over another. Empty when it is not known when each word is spoken.
    pub words: Vec<HistoryWord>,
    /// In milliseconds.
    pub duration: u32,
}

/// The text is the person's, so it stays out of a debug print.
impl std::fmt::Debug for HistoryTrack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HistoryTrack")
            .field("words", &self.words.len())
            .field("duration", &self.duration)
            .finish_non_exhaustive()
    }
}

/// A word, or a sentence where only that is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct HistoryWord {
    /// Its place in the text, in UTF-16 units.
    pub start: u32,
    pub end: u32,
    /// When it is spoken, in milliseconds.
    pub at: u32,
}

/// The entry being heard again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct HistoryPlayback {
    pub id: String,
    pub playing: bool,
    /// In milliseconds.
    pub at: u32,
}

/// The text is the person's, so it stays out of a debug print.
impl std::fmt::Debug for HistoryEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HistoryEntry")
            .field("id", &self.id)
            .field("kind", &self.kind)
            .field("at", &self.at)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum HistoryKind {
    Reading,
    Dictation,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase", default)]
pub struct HistoryQuery {
    pub search: String,
    /// None is both.
    pub kind: Option<HistoryKind>,
    pub favorites: bool,
    /// The `next` of the page before. None is the newest.
    pub after: Option<String>,
}

/// Newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct HistoryPage {
    pub entries: Vec<HistoryEntry>,
    pub next: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_debug_print_of_an_entry_has_no_text() {
        let entry = HistoryEntry {
            id: "1".to_owned(),
            kind: HistoryKind::Dictation,
            text: "segredo".to_owned(),
            truncated: false,
            at: "2026-01-01T00:00:00Z".to_owned(),
            favorite: false,
            has_audio: true,
            was_edited: true,
            file: None,
        };
        assert!(!format!("{entry:?}").contains("segredo"));
        let track = HistoryTrack {
            text: "segredo".to_owned(),
            words: Vec::new(),
            duration: 1,
        };
        assert!(!format!("{track:?}").contains("segredo"));
    }
}
