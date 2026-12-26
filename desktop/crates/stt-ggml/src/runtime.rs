//! What has to happen once per process, and the loading of models.

use std::path::Path;

use audie_dictation::vad::VadError;
use audie_speech::SpeechError;
use transcribe_cpp::{Backend, BackendMask, Model, ModelOptions};

use crate::error::load_failed;
use crate::{GgmlTranscriber, SileroDetector};

/// The processor a model runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compute {
    /// Metal on macOS, Vulkan on Windows and Linux. Nothing falls back to the CPU by itself: a
    /// computer or a build without it refuses to load, and the caller chooses what to do.
    Gpu,
    Cpu,
}

impl Compute {
    fn backend(self) -> Backend {
        match self {
            Self::Gpu if cfg!(target_os = "macos") => Backend::Metal,
            Self::Gpu => Backend::Vulkan,
            // The accelerator is part of the CPU: Accelerate on macOS.
            Self::Cpu => Backend::CpuAccel,
        }
    }
}

/// The engine, ready to load models.
#[derive(Debug, Clone, Copy)]
pub struct Runtime(());

impl Runtime {
    /// Registers the processors this process may ever use. With [`Compute::Cpu`] no GPU driver is
    /// loaded, which is what a process that starts after a GPU fault needs.
    ///
    /// Call it before any other thread uses the engine. The choice cannot change afterwards.
    ///
    /// # Errors
    ///
    /// [`SpeechError::LoadFailed`] when no processor can be used, or when the process had already
    /// started with another choice. [`SpeechError::ProcessorTooOld`] where running it would end the
    /// process.
    pub fn start(widest: Compute) -> Result<Self, SpeechError> {
        if !is_processor_enough() {
            return Err(SpeechError::ProcessorTooOld);
        }
        transcribe_cpp::init_logging();
        let allowed = BackendMask::for_backend(widest.backend());
        transcribe_cpp::init_backends_with(None::<&Path>, allowed)
            .map_err(|error| load_failed(&error))?;
        Ok(Self(()))
    }

    /// Loads a speech model.
    ///
    /// # Errors
    ///
    /// [`SpeechError::ModelMissing`] when there is no file, and [`SpeechError::LoadFailed`] when it
    /// is not a speech model or `compute` is not there. After the second one with
    /// [`Compute::Gpu`], [`Compute::Cpu`] may still work.
    pub fn load_transcriber(
        self,
        model: &Path,
        compute: Compute,
    ) -> Result<GgmlTranscriber, SpeechError> {
        load(model, compute)
            .and_then(|model| GgmlTranscriber::new(&model))
            .map_err(|error| load_failed(&error))
    }

    /// Loads a Silero voice detector, always on the CPU: one frame costs less than a trip to the GPU.
    ///
    /// # Errors
    ///
    /// [`VadError::Detector`] when the file is missing or is not a detector for this audio.
    pub fn load_detector(self, model: &Path) -> Result<SileroDetector, VadError> {
        SileroDetector::new(&load(model, Compute::Cpu).map_err(|e| VadError::Detector(e.into()))?)
    }
}

/// With `vulkan` the engine has a build for each processor, and picks one. Without it there is one
/// build for all, with what the build turns on where `GGML_NATIVE` is off.
fn is_processor_enough() -> bool {
    #[cfg(all(
        target_arch = "x86_64",
        not(target_os = "macos"),
        not(feature = "vulkan")
    ))]
    return std::arch::is_x86_feature_detected!("avx2")
        && std::arch::is_x86_feature_detected!("fma")
        && std::arch::is_x86_feature_detected!("f16c")
        && std::arch::is_x86_feature_detected!("bmi2");
    #[cfg(not(all(
        target_arch = "x86_64",
        not(target_os = "macos"),
        not(feature = "vulkan")
    )))]
    true
}

fn load(path: &Path, compute: Compute) -> transcribe_cpp::Result<Model> {
    Model::load_with(
        path,
        &ModelOptions {
            backend: compute.backend(),
            ..Default::default()
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_process_started_for_the_cpu_never_allows_a_gpu() {
        let cpu = BackendMask::for_backend(Compute::Cpu.backend());
        assert_eq!(cpu, BackendMask::CPU);
        let gpu = BackendMask::for_backend(Compute::Gpu.backend());
        assert!(gpu.contains(BackendMask::CPU) && gpu != BackendMask::CPU);
    }

    #[test]
    fn a_missing_file_is_a_missing_model_and_a_wrong_one_does_not_load() {
        let runtime = Runtime::start(Compute::Cpu).unwrap();
        let load = |path: &str| runtime.load_transcriber(Path::new(path), Compute::Cpu);
        assert_eq!(
            load("/nowhere/model.gguf").unwrap_err(),
            SpeechError::ModelMissing
        );
        let this_file = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml");
        assert!(matches!(
            load(this_file).unwrap_err(),
            SpeechError::LoadFailed { .. }
        ));
        assert!(matches!(
            runtime.load_detector(Path::new(this_file)),
            Err(VadError::Detector(_))
        ));
    }
}
