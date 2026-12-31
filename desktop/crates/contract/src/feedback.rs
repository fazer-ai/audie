use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum FeedbackKind {
    Problem,
    Suggestion,
}

/// What the person wrote. No `Debug`, so it cannot be logged.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Feedback {
    pub kind: FeedbackKind,
    pub message: String,
    pub email: Option<String>,
    /// The language the window is in.
    pub locale: String,
}

/// What goes along with a feedback, for the person to see before sending.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct FeedbackContext {
    pub version: String,
    /// "macOS 27.3 (aarch64)".
    pub system: String,
    /// The last things that went wrong, the oldest first. Only a problem takes them.
    pub errors: Vec<FeedbackFailure>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct FeedbackFailure {
    pub code: String,
    /// In UTC, as in "2026-12-25T12:00:00Z".
    pub at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum FeedbackOutcome {
    Sent,
    /// Kept on this computer, as the ones below, to go when there is a connection.
    Offline,
    /// Too many came from here in a short time.
    TooMany,
    /// The server is down, or is not taking any now.
    NotTaken,
}
