//! From the text a person selects to what a voice engine speaks, and back to
//! the text on screen.
//!
//! The steps of a read, in order:
//! 1. [`markdown::to_display_text`] turns the selection into the display text.
//! 2. [`chunker::plan_read`] cuts it into chunks, one sentence each.
//! 3. [`speech::ChunkPreparer`] spells each chunk out in the languages of its
//!    passages ([`language`], [`normalizer`]) and applies the user's
//!    dictionary ([`pronunciation`]).
//! 4. [`timing::ChunkTimelineBuilder`] tells which part of the display text is
//!    spoken when, from the engine's words or an estimate.
//!
//! [`speech::SpeechRules`] holds what the user chose for the read, and steps 2
//! and 3 take the same value. Nothing here does I/O, keeps settings or logs user
//! text: `Debug` shows lengths in its place.

pub mod chunker;
pub mod language;
pub mod markdown;
pub mod normalizer;
pub mod pronunciation;
mod pt_br;
pub mod speech;
pub mod timing;
