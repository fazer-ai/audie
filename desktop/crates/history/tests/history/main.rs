//! The history through its public API, over real files in a temporary folder.

#![allow(
    clippy::unwrap_used,
    reason = "clippy.toml allows it in tests, which leaves out the helpers beside them"
)]

mod entries;
mod import_history;
mod import_settings;
mod listing;
mod recovery;
mod retention;
mod scale;
mod sound;
mod support;
