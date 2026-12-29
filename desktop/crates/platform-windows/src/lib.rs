//! `audie-platform` for Windows 10 and 11, and the window of the bar.
//!
//! [`WindowsPlatform`] hands out the reader and the inserter, which share one clipboard and one
//! thread for UI Automation. [`WindowsBar`] is the window `audie-overlay` draws on. Everything that
//! decides is written against the traits in `host`, and the calls to the system are in `sys`. The
//! tests of what decides run on every system.
#![cfg(any(target_os = "windows", test))]
#![cfg_attr(
    not(target_os = "windows"),
    allow(dead_code, reason = "a few things are used only by `sys`")
)]

mod bar;
mod clipboard;
mod focus;
mod formats;
mod host;
mod insertion;
mod keys;
mod lines;
mod microphone;
#[cfg(target_os = "windows")]
mod permissions;
#[cfg(target_os = "windows")]
mod platform;
mod private;
mod reach;
mod selection;
mod startup;
#[cfg(target_os = "windows")]
pub mod store;
#[cfg(target_os = "windows")]
mod sys;
#[cfg(test)]
mod tests;

#[cfg(target_os = "windows")]
pub use bar::WindowsBar;
#[cfg(target_os = "windows")]
pub use permissions::WindowsPermissions;
#[cfg(target_os = "windows")]
pub use platform::{WindowsPlatform, WindowsSelectionReader, WindowsTextInserter};

pub use startup::{AtStart, Startup, at_start, while_open};

/// The person asked the system for less movement.
#[cfg(target_os = "windows")]
#[must_use]
pub fn reduced_motion() -> bool {
    sys::settings::reduced_motion()
}
