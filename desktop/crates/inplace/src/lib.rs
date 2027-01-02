//! The word being read, marked over the text of the app it was selected in.
//!
//! This crate decides what is drawn and where, and calls no system. A backend
//! per system finds the text and draws the panel, behind three traits:
//!
//! - [`TextSurface`]: where a range of the selection is, its text and its font.
//!   A text read from a picture of the screen has one for every system ([`picture`]), which asks
//!   only for what is on the screen ([`picture::Screens`]).
//! - [`Panel`]: the window the highlight is drawn on.
//! - [`Upkeep`]: what the backend changed in other apps, to be undone.
//!
//! The app starts a [`Highlighter`] with them, gives it each selection and the
//! events of the reading, and shows the text itself while the highlight says it
//! is not in place. That happens whenever the text cannot be placed or stops
//! being what was selected: every word is checked against the app before it is
//! drawn over, so a mistake is a missing highlight, not one on the wrong word.
//!
//! Coordinates carry their space in their type ([`space`]), and sizes fixed here
//! are in points, multiplied by the scale of the display.
//!
//! What backends share or need decided for them is here too: placing words in a
//! Chromium page ([`word_walk`]), finding its font ([`font_match`]), giving its
//! accessibility mode back ([`chromium`]), whether a word can be drawn again
//! over itself ([`ink`]), the colors ([`color`], [`palette`]) and what a
//! coordinate means on Ubuntu ([`gnome`]).

pub mod capability;
pub mod chromium;
pub mod color;
mod controller;
mod decide;
mod display_map;
pub mod font_match;
pub mod gnome;
mod host;
pub mod ink;
pub mod layout;
pub mod palette;
mod panel;
pub mod picture;
mod plausible;
pub mod space;
mod surface;
pub mod word_walk;

pub use capability::Capability;
pub use display_map::{PICTURE, same_text};
pub use host::{HighlightOptions, Highlighter, InPlaceHighlight, ReadingEvent, Upkeep};
pub use panel::{Panel, PanelFrame};
pub use plausible::Bounds;
pub use surface::{SurfaceError, TextSurface, WindowRef, WindowState};
