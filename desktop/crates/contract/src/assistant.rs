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

/// Whether there is a key for the address in the settings. The key itself never gets to the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum AssistantKey {
    Missing,
    Saved,
    /// The keychain of the system is locked, or is not there.
    Unavailable,
}
