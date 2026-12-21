//! The word being read, drawn in place over the text in the app it was
//! selected from (macOS only).
//!
//! When the speak shortcut reads the selection through Accessibility, the
//! read also records where it is: the element, its window, the path that
//! places a range in it (a `CFRange` or WebKit's text markers) and the
//! selection's start. A worker follows the read's events (`reading-segment`,
//! `reading-chunk`, `reading-progress`, `reading-ended`, handed over in Rust
//! by the read's host, never through a webview), maps the display text's
//! offsets back to the raw selection ([`display_map`]), asks the app where
//! each word is and paints a click-through panel right above the source
//! window. The overlay then shows only its controls.
//!
//! Chromium browsers and Electron apps give word rectangles only in their
//! complete accessibility mode, which the read turns on while it reads from
//! them and off after ([`chromium`]), and their text is placed by walking
//! the page's words ([`word_walk`]). Until the mode applies, a couple of
//! seconds, the overlay shows the text.
//!
//! It falls back to the text in the overlay ([`decide`]) when the selection
//! came from the synthetic copy, the app has no path to place a range, the
//! first word's rectangle makes no sense (a Chromium page that never turns
//! its mode on), the app's text no longer matches, or the element or window
//! is gone. On Windows and
//! Linux the overlay always shows the text: their selection reads (the
//! clipboard, PRIMARY) know nothing of where the text is on screen.

#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

pub mod chromium;
pub mod controller;
pub mod decide;
pub mod display_map;
pub mod font_match;
pub mod geometry;
pub mod palette;
pub mod word_walk;

#[cfg(target_os = "macos")]
pub mod macos;

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::AppHandle;

use crate::timeline::{ChunkTimeline, ReadingEnded, ReadingProgress, ReadingSegment};

/// Whether the read's highlight is drawn over the source app. The overlay
/// shows only its controls while `active`, and the text otherwise.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type, tauri_specta::Event)]
pub struct InPlaceHighlight {
    pub read_id: u64,
    pub active: bool,
}

/// A reading event, as the read's host emits it.
pub enum ReadingEvent {
    Segment(ReadingSegment),
    Chunk(ChunkTimeline),
    Progress(ReadingProgress),
    Ended(ReadingEnded),
}

/// Starts the in-place highlight with the app. Does nothing off macOS.
pub fn init(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    macos::init(app);
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

/// The app is quitting: turns off the accessibility mode the highlight
/// turned on in Chromium apps. Does nothing off macOS.
pub fn shutdown() {
    #[cfg(target_os = "macos")]
    macos::shutdown();
}

/// Hands a reading event to the in-place highlight. Does nothing off macOS.
pub fn forward(app: &AppHandle, event: ReadingEvent) {
    #[cfg(target_os = "macos")]
    macos::forward(app, event);
    #[cfg(not(target_os = "macos"))]
    let _ = (app, event);
}
