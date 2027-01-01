use serde::{Deserialize, Serialize};

use crate::AppError;

/// A model the app can download: what it is, and how it is on this computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub id: String,
    pub kind: ModelKind,
    /// A product name, the same in every language.
    pub name: String,
    pub languages: Vec<String>,
    /// Whole megabytes: a byte count does not fit a JavaScript number by contract.
    pub size_mb: u32,
    pub license: String,
    /// Who made it and what was changed, which the license asks to be shown.
    pub credit: String,
    /// The one the app picks when the person does not.
    pub recommended: bool,
    pub state: ModelState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum ModelKind {
    Transcription,
    Voices,
    /// Finds the text in a picture.
    Pictures,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum ModelState {
    /// `error` is why the last try failed.
    Available {
        error: Option<AppError>,
    },
    Downloading {
        percent: u8,
    },
    /// The bytes are here and are being checked.
    Verifying,
    Installed,
}

/// A voice that can read, from the system or from an installed model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Voice {
    /// Names the engine too, so it is unique among all of them.
    pub id: String,
    pub name: String,
    /// `pt-BR`.
    pub language: String,
    /// The product the voice comes from, to group the list. None is the system.
    pub source: Option<String>,
    /// The one that reads its language while the person has not chosen another.
    pub automatic: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Devices {
    pub inputs: Vec<Device>,
    pub outputs: Vec<Device>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: String,
    pub name: String,
}
