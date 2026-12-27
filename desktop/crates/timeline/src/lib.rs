//! Which part of a text is spoken when.
//!
//! The contract the word highlight is built on, in three parts:
//! - **Timelines**: [`ChunkTimeline`] and its [`TimedSpan`]s say when each
//!   sentence and word is spoken, and [`EngineWord`] is what an engine reports.
//! - **Offset maps**: an [`OffsetMap`] goes from the text an engine speaks back
//!   to the text on screen, through every rewrite in between. [`align`]
//!   recovers one when no rule recorded it.
//! - **Units**: [`Utf16Index`] converts positions between the units each
//!   system counts text in.
//!
//! Times are samples of the read's stream at the read's rate (the domain of the
//! player's `played` counter). Text positions are UTF-8 bytes inside Rust and
//! UTF-16 code units in everything that leaves the process (events, the history
//! file). Nothing here prints user text: `Debug` shows lengths in its place.

pub mod align;
mod chunk;
mod engine;
mod history;
mod offset_map;
mod plan;
mod reading;
mod utf16;

pub use chunk::{ChunkTimeline, FallbackReason, Granularity, TimedSpan, TimingSource};
pub use engine::EngineWord;
pub use history::{HISTORY_TIMELINE_VERSION, HistoryTimeline};
pub use offset_map::{Edit, MapError, OffsetMap};
pub use plan::{ChunkText, ReadPlan, SpokenRun};
pub use reading::{PlaybackState, ReadingEndReason, ReadingEnded, ReadingProgress, ReadingSegment};
pub use utf16::Utf16Index;
