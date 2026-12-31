use serde::{Deserialize, Serialize};

/// What a text is rewritten for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum AssistantUse {
    Reading,
    Dictation,
}

/// What the app asks the AI for by itself, for the person to read and to start from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct AssistantTexts {
    pub reading: String,
    /// `reading` in every language of the app. One of these that was saved is not the person's.
    pub every_reading: Vec<String>,
    pub dictation: Vec<Preset>,
}

/// The window has its name, in the language of the person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    pub id: String,
    pub instructions: String,
}

/// The key for the address in the settings. The key itself never gets to the window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum AssistantKey {
    Missing,
    /// `end` is the last characters, to tell which one it is. None when it is too short for that.
    Saved {
        end: Option<String>,
    },
    /// The keychain of the system is locked, or is not there.
    Unavailable,
}
