//! Kokoro-82M and Canora Portuguese as an [`audie_speech::Synthesizer`], on the CPU with ONNX
//! Runtime, with the time of each word.
//!
//! A text becomes phonemes ([`Phonemizer`], in practice [`Espeak`], a program of its own), the
//! network turns the phonemes into sound and says how long each one takes, and the speed is applied
//! to that sound at the end, moving the times of the words with it.
//!
//! ```no_run
//! use std::path::Path;
//! use audie_tts_onnx::{Espeak, Model, OnnxRuntime, OnnxSynthesizer};
//!
//! let runtime = OnnxRuntime::start()?;
//! let espeak = Espeak::new(Path::new("/app/espeak-ng"), Path::new("/app/espeak-ng-data"))?;
//! let folder = Path::new("/models/canora-portuguese");
//! let engine = OnnxSynthesizer::load(&runtime, Model::Canora, folder, Box::new(espeak), 8)?;
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod language;
mod model;
mod network;
mod phonemes;
mod phonemizer;
mod rendering;
mod synthesizer;
mod voices;

pub use language::Language;
pub use model::Model;
pub use network::OnnxRuntime;
pub use phonemizer::{Espeak, Phonemizer, PhonemizerError};
pub use synthesizer::OnnxSynthesizer;
pub use voices::installed_voices;
