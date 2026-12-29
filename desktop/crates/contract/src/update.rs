use serde::{Deserialize, Serialize};

use crate::AppError;

/// What is known about a newer version of the app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum UpdateState {
    /// Nobody asked yet.
    #[default]
    Unknown,
    Checking,
    UpToDate,
    /// `by_hand` when this copy cannot replace itself, such as one from a `.deb`.
    #[serde(rename_all = "camelCase")]
    Available {
        version: String,
        by_hand: bool,
    },
    /// `percent` is None while the size is not known. The app opens again by itself at the end.
    Installing {
        percent: Option<u8>,
    },
    Failed {
        error: AppError,
    },
}

/// Outside of the app, in the browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum Page {
    /// Where the newest version is downloaded.
    Download,
    Source,
    /// The list of who wants to be told of audie Pro, on the site.
    Waitlist,
    Licenses,
    /// The folder with what the app wrote about itself, for when something goes wrong.
    Logs,
    /// The settings of Windows where the person says what opens with it.
    Startup,
}
