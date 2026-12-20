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
//! It falls back to the text in the overlay ([`decide`]) when the selection
//! came from the synthetic copy, the app has no path to place a range, the
//! first word's rectangle makes no sense (Chrome's web content), the app's
//! text no longer matches, or the element or window is gone. On Windows and
//! Linux the overlay always shows the text: their selection reads (the
//! clipboard, PRIMARY) know nothing of where the text is on screen.

#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

pub mod controller;
pub mod decide;
pub mod display_map;
pub mod geometry;
pub mod palette;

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

/// Hands a reading event to the in-place highlight. Does nothing off macOS.
pub fn forward(app: &AppHandle, event: ReadingEvent) {
    #[cfg(target_os = "macos")]
    macos::forward(app, event);
    #[cfg(not(target_os = "macos"))]
    let _ = (app, event);
}
