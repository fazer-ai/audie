//! The engines that run in a process of their own. This file is both ends: what the child loads, and
//! how the app starts it.

use std::path::PathBuf;

use audie_speech::{Cancel, SpeechError, Synthesizer, Transcriber};
use audie_stt_ggml::{Compute, Runtime};
use audie_tts_onnx::{Espeak, Model, OnnxRuntime, OnnxSynthesizer};
use audie_worker::process::Program;
use audie_worker::{
    Device, Load, Loaded, Patience, RemoteSynthesizer, RemoteTranscriber, WorkerSetup,
    serve_synthesizer, serve_transcriber,
};
use serde::{Deserialize, Serialize};
use tracing_subscriber::EnvFilter;

use crate::system;

const BUILD: &str = env!("CARGO_PKG_VERSION");
const VOICE: &str = "--speech-worker=tts";
const DICTATION: &str = "--speech-worker=stt";

/// More than this and the voice gets no faster, but the computer gets slower.
const MAX_THREADS: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct VoiceModel {
    pub(crate) kind: VoiceKind,
    pub(crate) folder: PathBuf,
    pub(crate) espeak: EspeakFiles,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum VoiceKind {
    Kokoro,
    Canora,
}

impl VoiceKind {
    pub(crate) fn model(self) -> Model {
        match self {
            Self::Kokoro => Model::Kokoro,
            Self::Canora => Model::Canora,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct EspeakFiles {
    pub(crate) program: PathBuf,
    pub(crate) data: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct DictationModel {
    pub(crate) file: PathBuf,
}

/// Turns this process into a worker when it was started as one, and then never returns.
pub(crate) fn serve_if_asked() {
    let argument = std::env::args().nth(1);
    match argument.as_deref() {
        Some(VOICE) => {
            log_to_the_app();
            serve_synthesizer(BUILD, load_voices)
        }
        Some(DICTATION) => {
            log_to_the_app();
            serve_transcriber(BUILD, load_dictation)
        }
        _ => {}
    }
}

/// The app reads what a worker writes to stderr.
fn log_to_the_app() {
    let started = tracing_subscriber::fmt()
        // The runtime warns a hundred times about a model that works.
        .with_env_filter(EnvFilter::new("warn,ort=error"))
        .with_ansi(false)
        .without_time()
        .with_writer(std::io::stderr)
        .try_init();
    if started.is_err() {
        tracing::debug!("logging had already started");
    }
}

/// Half of the processors, so the app in front stays smooth. A small computer gives all but one, or the
/// voice would not keep up with its own speech.
fn threads(all: usize) -> usize {
    all.div_ceil(2)
        .max(all.saturating_sub(1).min(4))
        .clamp(1, MAX_THREADS)
}

fn load_voices(load: Load<VoiceModel>) -> Result<Loaded<dyn Synthesizer>, SpeechError> {
    let VoiceModel {
        kind,
        folder,
        espeak,
    } = load.config;
    let runtime = OnnxRuntime::start()?;
    let espeak =
        Espeak::new(&espeak.program, &espeak.data).map_err(|error| SpeechError::LoadFailed {
            detail: error.to_string(),
        })?;
    let threads = threads(std::thread::available_parallelism().map_or(1, std::num::NonZero::get));
    let engine = OnnxSynthesizer::load(&runtime, kind.model(), &folder, Box::new(espeak), threads)?;
    Ok(Loaded {
        engine: Box::new(engine),
        on_gpu: false,
    })
}

fn load_dictation(load: Load<DictationModel>) -> Result<Loaded<dyn Transcriber>, SpeechError> {
    // Where the computer has none, the load fails and the app asks again for the processor.
    let has_gpu = cfg!(any(
        all(target_os = "macos", target_arch = "aarch64"),
        feature = "vulkan"
    ));
    let compute = match load.device {
        Device::Auto if has_gpu => Compute::Gpu,
        Device::Auto | Device::CpuOnly => Compute::Cpu,
    };
    let engine = Runtime::start(compute)
        .map_err(|error| refusal(error, system::is_intel_on_apple()))?
        .load_transcriber(&load.config.file, compute)?;
    Ok(Loaded {
        engine: Box::new(engine),
        on_gpu: compute == Compute::Gpu,
    })
}

/// Rosetta looks like an old processor to the engine, and what solves it is the right version.
fn refusal(error: SpeechError, intel_on_apple: bool) -> SpeechError {
    match error {
        SpeechError::ProcessorTooOld if intel_on_apple => SpeechError::IntelOnApple,
        error => error,
    }
}

pub(crate) fn start_voices(
    model: VoiceModel,
    cancel: &Cancel,
) -> Result<RemoteSynthesizer, SpeechError> {
    RemoteSynthesizer::load(setup(VOICE, Patience::SYNTHESIS)?, &load(model), cancel)
}

pub(crate) fn start_dictation(
    model: DictationModel,
    cancel: &Cancel,
) -> Result<RemoteTranscriber, SpeechError> {
    RemoteTranscriber::load(
        setup(DICTATION, Patience::TRANSCRIPTION)?,
        &load(model),
        cancel,
    )
}

fn load<C>(config: C) -> Load<C> {
    Load {
        config,
        device: Device::Auto,
    }
}

fn setup(argument: &str, patience: Patience) -> Result<WorkerSetup, SpeechError> {
    let program = Program::this_app(argument, BUILD).map_err(|error| SpeechError::LoadFailed {
        detail: error.to_string(),
    })?;
    Ok(WorkerSetup::new(program, patience))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_rosetta_turns_an_old_processor_into_the_wrong_version() {
        let refused = |intel_on_apple| refusal(SpeechError::ProcessorTooOld, intel_on_apple).code();
        assert_eq!(refused(true), "intel_on_apple");
        assert_eq!(refused(false), "processor_too_old");
        assert_eq!(
            refusal(SpeechError::ModelMissing, true),
            SpeechError::ModelMissing
        );
    }

    #[test]
    fn a_small_computer_reads_with_all_but_one_processor() {
        let given = [1, 2, 4, 6, 8, 10, 32].map(threads);
        assert_eq!(given, [1, 1, 3, 4, 4, 5, 8]);
    }
}
