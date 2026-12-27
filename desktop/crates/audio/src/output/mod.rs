//! Playing a reading.
//!
//! The sound goes through these, each in its own file:
//!
//! 1. [`queue`] holds the segments as they were made, until they were heard.
//! 2. [`feeder`] brings them to the rate of the device, half a second ahead.
//! 3. [`render`] is what the device calls, and never waits for anything.
//! 4. [`heard`] turns what the device was given, and when it plays it, back into a sample of a
//!    segment.
//!
//! [`worker`] runs them on a thread of its own and [`player`] is the handle the app holds. Because
//! the queue keeps what was not heard yet, losing the device only means feeding another one from the
//! sample that [`heard`] says.

mod feeder;
mod heard;
mod player;
mod queue;
mod render;
mod shared;
mod worker;

#[cfg(test)]
mod tests;

use crate::{AudioError, Device, DeviceId};

pub use player::{Feed, PlayOptions, Playback, Player, PlayerEvent, SegmentFeed};
pub use queue::PushError;
pub use render::Render;
pub use shared::{PlayState, Position};

/// The devices sound comes out of.
pub trait Outputs: Send + Sync {
    fn list(&self) -> Result<Vec<Device>, AudioError>;

    /// The device with this id, or the default one of the system. Makes no sound yet.
    fn open(&self, id: Option<&DeviceId>) -> Result<Box<dyn OpenOutput>, AudioError>;
}

/// A device that was found and is not running.
pub trait OpenOutput {
    /// None when the system does not name it.
    fn id(&self) -> Option<DeviceId>;

    /// Frames per second the device takes.
    fn rate(&self) -> u32;

    /// Starts calling `render` for sound. `failed` is for when the device is gone, or is no longer
    /// the default one it was opened as: the stream is then of no use, and another is opened.
    fn start(
        self: Box<Self>,
        render: Render,
        failed: Box<dyn Fn() + Send>,
    ) -> Result<Box<dyn OutputStream>, AudioError>;
}

/// A running device. Dropping it closes it. It stays on the thread that opened it.
pub trait OutputStream {}
