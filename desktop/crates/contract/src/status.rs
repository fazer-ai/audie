use serde::{Deserialize, Serialize};

/// Everything the UI shows about the running app. Sent whole: a window can open at any time, and
/// one that missed a message still ends up right.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct AppStatus {
    pub activity: Activity,
    pub permissions: Permissions,
    /// The last thing the person should know, until the next activity.
    pub notice: Option<Notice>,
    /// Shortcuts of the settings the system refused, usually because another app holds them.
    pub refused_shortcuts: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Activity {
    #[default]
    Idle,
    /// `ready` once the microphone is open, `locked` once the key can be let go.
    Recording {
        ready: bool,
        locked: bool,
    },
    Transcribing,
    Inserting,
    /// The person is choosing a part of the screen to be read.
    Choosing,
    /// `speaking` once there is sound.
    Reading {
        speaking: bool,
        paused: bool,
    },
}

/// A notice, by the code the UI has a sentence for. `error` is the cause, when it is known.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    pub code: String,
    pub error: Option<crate::AppError>,
}

/// How much the system lets the app do. `Limited` is macOS 27.3 and later, where the person can
/// allow some apps and not others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum Access {
    #[default]
    Unknown,
    /// Not asked yet.
    NotAsked,
    Denied,
    Limited,
    Full,
    /// The system has no such permission.
    NotNeeded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Permissions {
    pub accessibility: Access,
    pub microphone: Access,
    /// Seeing the screen, to read what is written in a part of it.
    pub screen: Access,
    /// Shortcuts that work in the other apps, which GNOME gives only when the person agrees.
    pub shortcuts: Access,
    /// The other apps saying what is in them, which Ubuntu leaves off: where a word is, and that a
    /// field is for a password.
    pub support: Access,
}

/// What a button, the tray or the command line can ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum Trigger {
    Dictate,
    Read,
    ReadScreen,
    Pause,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum Topic {
    Settings,
    Status,
    Models,
    Voices,
    Devices,
    History,
    /// The entry of the history being heard again.
    Playback,
    /// The files being transcribed.
    Files,
    Update,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub platform: String,
    /// Why the word being read cannot be marked over other apps here, when it cannot.
    pub highlight_problem: Option<String>,
    /// Whether a part of the screen can be read here.
    pub can_read_screen: bool,
    /// Whether the system tells when the keys of a shortcut are let go.
    pub can_hold_shortcut: bool,
    /// The version for Intel is on a Mac with an Apple chip, and the person has not chosen to go on.
    pub intel_on_apple: bool,
    /// The Microsoft Store installed this copy, and is who updates it.
    pub from_store: bool,
}
