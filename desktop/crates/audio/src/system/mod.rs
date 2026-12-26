//! The real devices.

mod connection;
#[cfg(target_os = "macos")]
mod coreaudio;
mod microphones;
mod outputs;

pub use microphones::SystemMicrophones;
pub use outputs::SystemOutputs;
