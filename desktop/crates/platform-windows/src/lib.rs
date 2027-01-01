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
mod menu;
mod microphone;
mod missed;
#[cfg(target_os = "windows")]
mod permissions;
mod picture;
#[cfg(target_os = "windows")]
mod platform;
mod private;
mod reach;
#[cfg(target_os = "windows")]
mod screen;
mod selection;
mod slant;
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
#[cfg(target_os = "windows")]
pub use screen::WindowsScreenReader;

pub use startup::{AtStart, Startup, at_start, while_open};

/// This window of the app, given by its handle, never waits for a menu that does not show. Without this
/// it freezes after Alt pressed alone, which tao does to bring it to the front when Windows does not let
/// it, and after Esc in the menu of the window.
///
/// Only on the thread of the window.
#[cfg(target_os = "windows")]
pub fn wait_for_no_hidden_menu(window: isize) -> Result<(), audie_platform::PlatformError> {
    sys::menu::wait_for_no_hidden_menu(window).map_err(|error| sys::failed("the window", &error))
}

/// The person asked the system for less movement.
#[cfg(target_os = "windows")]
#[must_use]
pub fn reduced_motion() -> bool {
    sys::settings::reduced_motion()
}
