//! The `audie-speech` traits over a worker process, on both ends.

mod client;
mod pcm;
mod remote;
mod serve;
mod wire;

pub use client::{Allowance, Patience, WorkerSetup};
pub use remote::{RemoteSynthesizer, RemoteTranscriber};
pub use serve::{Loaded, serve_synthesizer, serve_transcriber};
pub use wire::{Device, Load};
