//! Sound out and sound in, and the only crate that opens an audio device.
//!
//! - [`Player`] plays the sound of a reading while it is still being made, says which sample is
//!   being heard, and moves to another device without losing its place.
//! - [`Recorder`] records speech from the microphone [`choose_microphone`] picks, at the rate the
//!   transcription takes.
//!
//! Both are plain logic over [`Outputs`] and [`Microphones`]. [`SystemOutputs`] and
//! [`SystemMicrophones`] are the real devices, and nothing outside them calls the system.
//!
//! Sound is one channel of `f32` from -1 to 1 everywhere. What the microphone heard belongs to the
//! person: no type here prints it.

mod clock;
mod device;
mod error;
mod input;
mod output;
mod resample;
mod system;

pub use device::{Connection, Device, DeviceId};
pub use error::AudioError;
pub use input::{
    Capture, CaptureEnd, CaptureFailure, CaptureWarning, Level, Microphone, MicrophoneChoice,
    MicrophonePreference, MicrophoneReason, Microphones, RECORDING_RATE, RecordOptions, Recorded,
    Recorder, Recording, RecordingEvent, TakeAudio, choose_microphone,
};
pub use output::{
    Feed, OpenOutput, OutputStream, Outputs, PlayOptions, PlayState, Playback, Player, PlayerEvent,
    Position, PushError, Render, SegmentFeed,
};
pub use resample::Resampler;
pub use system::{SystemMicrophones, SystemOutputs};
