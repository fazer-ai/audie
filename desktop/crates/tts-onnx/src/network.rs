use std::path::Path;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::Duration;

use audie_speech::{Cancel, SpeechError};
use ort::environment::Environment;
use ort::ep::CPU;
use ort::session::builder::GraphOptimizationLevel;
use ort::session::{RunOptions, Session};
use ort::value::TensorRef;

use crate::voices::STYLE_SIZE;

/// How often a running network is told of a cancel.
const CANCEL_CHECK: Duration = Duration::from_millis(20);

/// ONNX Runtime. A process can only start it once, so the owner keeps it and lends it to each
/// model it loads.
#[derive(Debug, Clone)]
pub struct OnnxRuntime(Environment);

impl OnnxRuntime {
    /// Fails when the process has started it before, even if that one is gone.
    pub fn start() -> Result<Self, SpeechError> {
        let environment = ort::init().with_name("audie").with_telemetry(false).build();
        environment.map(Self).map_err(not_loaded)
    }
}

/// Phonemes to sound, at the normal speed.
pub(crate) trait Network: Send {
    /// `phonemes` has at least one and at most
    /// [`MOST_PHONEMES`](crate::rendering::MOST_PHONEMES), and `style` is one style of a voice.
    fn speak(
        &mut self,
        phonemes: &[i64],
        style: &[f32],
        cancel: &Cancel,
    ) -> Result<Spoken, SpeechError>;
}

/// What the network made of some phonemes.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Spoken {
    pub(crate) audio: Vec<f32>,
    /// How long each phoneme takes, in frames, with the silences at the start and the end.
    pub(crate) frames: Vec<i64>,
}

/// Kokoro-82M, or a model with its shape, on the CPU.
pub(crate) struct Kokoro(Session);

impl Kokoro {
    pub(crate) fn load(
        runtime: &OnnxRuntime,
        file: &Path,
        threads: usize,
    ) -> Result<Self, SpeechError> {
        if !file.is_file() {
            return Err(SpeechError::ModelMissing);
        }
        Self::session(runtime, file, threads)
            .map(Self)
            .map_err(not_loaded)
    }

    fn session(runtime: &OnnxRuntime, file: &Path, threads: usize) -> ort::Result<Session> {
        Session::builder(&runtime.0)?
            .with_optimization_level(GraphOptimizationLevel::Level3)?
            // The arena keeps the memory of the longest passage for as long as the model lives.
            .with_execution_providers([CPU::default().with_arena_allocator(false).build()])?
            // One step at a time, each on all the threads. The other way took a third longer on a
            // computer with four processors, and the same on a fast one.
            .with_parallel_execution(false)?
            .with_intra_threads(threads)?
            .commit_from_file(file)
    }

    fn run(
        &mut self,
        phonemes: &[i64],
        style: &[f32],
        options: &RunOptions,
    ) -> ort::Result<Spoken> {
        // A zero at each end stands for the silence around the phonemes.
        let mut padded = vec![0; phonemes.len() + 2];
        padded[1..=phonemes.len()].copy_from_slice(phonemes);
        // The network can speak faster by itself, but then it swallows phonemes.
        let speed = [1.0_f32];
        let outputs = self.0.run_with_options(
            ort::inputs![
                "input_ids" => TensorRef::from_array_view(([1, padded.len()], &*padded))?,
                "style" => TensorRef::from_array_view(([1, STYLE_SIZE], style))?,
                "speed" => TensorRef::from_array_view(([1_usize], &speed[..]))?,
            ],
            options,
        )?;
        // Kokoro calls the second output `duration` and Canora `durations`.
        let mut audio = None;
        let mut frames = None;
        for (name, value) in &outputs {
            match name {
                "waveform" => audio = Some(value.try_extract_tensor::<f32>()?.1.to_vec()),
                "duration" | "durations" => {
                    frames = Some(value.try_extract_tensor::<i64>()?.1.to_vec());
                }
                _ => {}
            }
        }
        match (audio, frames) {
            (Some(audio), Some(frames)) => Ok(Spoken { audio, frames }),
            _ => Err(ort::Error::new("the model gives no sound or no durations")),
        }
    }
}

impl Network for Kokoro {
    fn speak(
        &mut self,
        phonemes: &[i64],
        style: &[f32],
        cancel: &Cancel,
    ) -> Result<Spoken, SpeechError> {
        let options = RunOptions::new().map_err(failed)?;
        // A passage takes seconds on a busy machine, which is too long to keep the next one waiting.
        let spoken = std::thread::scope(|scope| {
            let (done, running) = channel::<()>();
            let options = &options;
            scope.spawn(move || {
                while running.recv_timeout(CANCEL_CHECK) == Err(RecvTimeoutError::Timeout) {
                    if cancel.is_cancelled() {
                        if let Err(error) = options.terminate() {
                            tracing::warn!(%error, "the model could not be stopped");
                        }
                        return;
                    }
                }
            });
            let spoken = self.run(phonemes, style, options);
            drop(done);
            spoken
        });
        if cancel.is_cancelled() {
            return Err(SpeechError::Cancelled);
        }
        spoken.map_err(failed)
    }
}

fn not_loaded(error: ort::Error) -> SpeechError {
    SpeechError::LoadFailed {
        detail: error.to_string(),
    }
}

fn failed(error: ort::Error) -> SpeechError {
    SpeechError::Failed {
        detail: error.to_string(),
    }
}
