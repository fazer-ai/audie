//! The types that cross between Rust and the UI, and the settings file.
//!
//! Plain data only. A name here is a contract with the TypeScript side, which is generated from it.
//! Nothing here carries a sentence for the user: codes and values travel, and the UI has the words.

mod assistant;
mod error;
mod feedback;
mod files;
mod history;
mod library;
mod settings;
mod status;
mod update;

pub use assistant::{AssistantKey, AssistantTexts, AssistantUse, Preset};
pub use error::AppError;
pub use feedback::{Feedback, FeedbackContext, FeedbackFailure, FeedbackKind, FeedbackOutcome};
pub use files::{FileJob, FileState};
pub use history::{
    HistoryEntry, HistoryKind, HistoryPage, HistoryPlayback, HistoryQuery, HistoryTrack,
    HistoryWord,
};
pub use library::{Device, Devices, Model, ModelKind, ModelState, Voice};
pub use settings::{
    Activation, AssistantSettings, BarPlace, DictationSettings, Effort, Fillers, Highlight,
    HighlightColor, HighlightStyle, HistoryKeep, HistorySettings, Language, Loudness, MAX_SPEED,
    MAX_WAIT, MIN_SPEED, MIN_WAIT, Onboarding, OnboardingStep, ProCard, Prompt, Pronunciation,
    ReadingSettings, Rewrite, SendWith, Settings, SettingsDocument, Theme, Tidy, speed_from_voice,
};
pub use status::{Access, Activity, AppInfo, AppStatus, Notice, Permissions, Topic, Trigger};
pub use update::{Page, UpdateState};
