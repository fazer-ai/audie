//! The running app, without a window and without Tauri.
//!
//! [`Coordinator`] owns one thread and the [`Session`](audie_session::Session) on it. Everything that
//! happens is an event sent to that thread, and everything the session asks for goes to one of two
//! drivers: [`DictationDriver`] and [`ReadingDriver`]. A driver starts the work and returns at once.
//! It answers later through its [`Reporter`].
//!
//! [`DictationPipeline`] is the real dictation driver: microphone, engine, clean-up and typing, each a
//! part it is given. [`ReadingPipeline`] is the real reading driver: selection, text, voice, sound and
//! the word being spoken.
//!
//! [`Files`] turns audio and video files into text beside them, with the engine of the dictation.
//!
//! What the UI shows is a snapshot ([`AppStatus`](audie_contract::AppStatus)) that the thread
//! publishes. A window that opens late reads the current one.

mod coordinator;
mod dictation;
mod driver;
mod files;
mod microphone;
mod reading;
mod rewrite;
mod thread;
mod voices;

pub use coordinator::{Coordinator, CoordinatorHandle, Observer};
pub use dictation::{
    Dictated, DictationOptions, DictationParts, DictationPipeline, Microphone, OnDictated,
    Recording,
};
pub use driver::{DictationDriver, NoDictation, ReadingDriver, Reporter};
pub use files::{FileDraft, FileParts, Files};
pub use microphone::{OnLevel, RecorderMicrophone};
pub use reading::{
    Highlighter, OnRead, Previewer, ReadText, ReadingOptions, ReadingParts, ReadingPipeline,
    Spoken, TAPE_RATE, Tape,
};
pub use rewrite::{NotRewritten, Passage, Rewrite};
pub use voices::{InstalledVoice, voices_to_read};
