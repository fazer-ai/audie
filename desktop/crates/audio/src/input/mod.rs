//! Recording speech.
//!
//! [`recorder`] keeps the sound and tells the app about it, [`choose`] picks the microphone and
//! [`health`] notices one that is open and does not hear. The device itself is behind
//! [`Microphones`].

mod choose;
mod health;
mod level;
mod recorder;

#[cfg(test)]
mod tests;

use crate::{AudioError, Device};

pub use choose::{MicrophoneChoice, MicrophonePreference, MicrophoneReason, choose_microphone};
pub use health::CaptureWarning;
pub use level::Level;
pub use recorder::{RecordOptions, Recorded, Recorder, Recording, RecordingEvent};

/// The rate of everything recorded, in one channel: what every transcription model takes.
pub const RECORDING_RATE: u32 = 16_000;

/// The microphones of the computer.
pub trait Microphones: Send + Sync {
    /// Without opening any of them, and without what only plays back the sound of the computer.
    fn list(&self) -> Result<Vec<Device>, AudioError>;

    /// Opens `device` and starts handing its sound over. It can take seconds, and it never shows a
    /// question of the system: without the permission it fails.
    fn open(&self, device: &Device, capture: Capture) -> Result<Box<dyn Microphone>, AudioError>;
}

/// Takes sound of one channel at [`RECORDING_RATE`], in order.
pub type TakeAudio = Box<dyn FnMut(&[f32]) + Send>;

/// Where the sound of one microphone goes. Both are called on ordinary threads, which they must not
/// hold for long.
pub struct Capture {
    pub audio: TakeAudio,
    /// The microphone stopped by itself. What it heard before was handed over.
    pub failed: Box<dyn FnOnce(CaptureFailure) + Send>,
}

/// An open microphone. Dropping it closes it.
pub trait Microphone: Send {
    /// Hands over what is still on its way, and closes the microphone.
    fn stop(self: Box<Self>) -> CaptureEnd;
}

/// How the capture ended.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CaptureEnd {
    /// Why it ended before it was told to, if it did.
    pub failure: Option<CaptureFailure>,
    /// Frames lost because the computer was too slow to take them, at the rate of the device.
    pub dropped_frames: u64,
}

/// Why a microphone stopped by itself. `detail` is for the log and never names the device.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CaptureFailure {
    /// Unplugged, out of reach, or taken over by a change of the system.
    #[error("the microphone went away")]
    DeviceLost,
    /// It went quiet without an error, or the computer slept.
    #[error("the microphone stopped sending sound")]
    Stalled,
    /// It opened and never sent anything.
    #[error("the microphone never sent sound")]
    NoSound,
    #[error("the microphone permission was taken away")]
    PermissionDenied,
    #[error("the recording failed: {detail}")]
    Failed { detail: String },
}

impl CaptureFailure {
    /// The stable code the UI looks the sentence up by.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::DeviceLost => "microphone_lost",
            Self::Stalled => "microphone_stalled",
            Self::NoSound => "microphone_no_sound",
            Self::PermissionDenied => "microphone_denied",
            Self::Failed { .. } => "recording_failed",
        }
    }
}
