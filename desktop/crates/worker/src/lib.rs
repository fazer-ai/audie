//! Runs a native speech engine in a process of its own, so a fault in a driver or in native code
//! ends that process and not the app, and ending the process gives all of its memory back.
//!
//! [`process`] is the generic half and knows nothing about speech: a [`Supervisor`] owns one child,
//! which is the app's own executable started with an argument, and [`process::serve`] is the loop
//! that runs in it.
//!
//! The speech half puts the `audie-speech` traits on both ends:
//!
//! - in the child, [`serve_transcriber`] and [`serve_synthesizer`] run any engine;
//! - in the app, [`RemoteTranscriber`] and [`RemoteSynthesizer`] implement the same traits, so the
//!   caller does not know there is a process.
//!
//! The app calls the serving side first thing in `main`, before anything else starts:
//!
//! ```no_run
//! use audie_speech::SpeechError;
//! use audie_worker::{Load, Loaded, serve_transcriber};
//! use serde::Deserialize;
//!
//! #[derive(Deserialize)]
//! struct Model {
//!     path: std::path::PathBuf,
//! }
//!
//! if std::env::args().nth(1).as_deref() == Some("--speech-worker=stt") {
//!     serve_transcriber(env!("CARGO_PKG_VERSION"), |load: Load<Model>| {
//!         // Build the engine from `load.config.path` here.
//!         Err(SpeechError::ModelMissing)
//!     });
//! }
//! ```
//!
//! [`Supervisor`]: process::Supervisor

pub mod process;
mod speech;

pub use speech::{
    Allowance, Device, Load, Loaded, Patience, RemoteSynthesizer, RemoteTranscriber, WorkerSetup,
    serve_synthesizer, serve_transcriber,
};
