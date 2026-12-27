//! The voices installed on the Mac (System Settings > Accessibility > Read & Speak), as an
//! [`audie_speech::Synthesizer`]. Nothing to download and no model to load.
//!
//! The system writes the sound into buffers and this crate hands them on: nothing here plays it.
//!
//! **The main thread has to run its run loop during a read**, because the system delivers the sound
//! there. The event loop of the app does. A process without one gets no sound and the read fails
//! after 20 seconds, and a read started on the main thread fails at once, since it would wait for
//! itself.

#![cfg(target_os = "macos")]

mod delivery;
mod feed;
mod speed;
mod synthesizer;
mod system;
mod voices;
mod words;

pub use speed::speed_range;
pub use synthesizer::AppleVoices;
pub use voices::{Quality, Voice, installed_voices};
