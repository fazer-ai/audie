//! Builds the [`ChunkTimeline`] of one chunk while it is synthesized.
//!
//! The read loop creates a builder per chunk, tells it where each part sent to
//! the engine lands in the chunk's audio ([`ChunkTimelineBuilder::on_part`]),
//! hands it the words the engine reports and the audio lengths, and takes a
//! [`ChunkTimelineBuilder::snapshot`] whenever it emits a revision. The last
//! one is [`ChunkTimelineBuilder::finish`].
//!
//! A word goes from the engine's text back to the display text in steps: part
//! to run, run's spoken text to the chunk's text by [`SpokenRun::map`], chunk's
//! text to the display text by [`ChunkText::to_display`], plus the restart
//! offset, in UTF-16. Words that land on the same stretch of the display text
//! become one block.
//!
//! [`ChunkTimeline`]: audie_timeline::ChunkTimeline
//! [`SpokenRun::map`]: audie_timeline::SpokenRun::map
//! [`ChunkText::to_display`]: audie_timeline::ChunkText::to_display

mod blocks;
mod builder;
mod estimate;
mod input;
#[cfg(test)]
mod tests;

pub use builder::ChunkTimelineBuilder;
pub use estimate::ReadPace;
pub use input::{ChunkIds, PartPlacement, PlanChunk, PreparedSpeech};
