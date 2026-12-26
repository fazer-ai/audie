//! What both clients share: opening the worker, one job in it, and what to do when the GPU fails.

use std::ops::ControlFlow;
use std::sync::Arc;
use std::time::{Duration, Instant};

use audie_speech::{Cancel, SpeechError};
use serde::Serialize;
use serde::de::{DeserializeOwned, IgnoredAny};
use serde_json::Value;

use super::wire::{Device, Load, Opened};
use crate::process::{Job, Launcher, Limits, Message, Now, Program, Supervisor, WorkerError};

/// How long a job may take: `times` the length of its sound, and never less than `floor`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Allowance {
    pub floor: Duration,
    pub times: u32,
}

impl Allowance {
    fn deadline(self, sound: Duration) -> Duration {
        sound.saturating_mul(self.times).max(self.floor)
    }
}

/// When a job counts as hung, by where the model runs. A hang on a GPU is tried again on the CPU, so
/// it is worth noticing soon. On the CPU, a slow computer must not pass for a hung one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Patience {
    pub gpu: Allowance,
    pub cpu: Allowance,
}

impl Patience {
    /// Some models take the same time for one second of sound as for thirty, hence the floors.
    pub const TRANSCRIPTION: Self = Self {
        gpu: Allowance {
            floor: Duration::from_secs(60),
            times: 10,
        },
        cpu: Allowance {
            floor: Duration::from_secs(300),
            times: 20,
        },
    };

    /// A voice slower than this cannot be listened to anyway.
    pub const SYNTHESIS: Self = {
        let allowance = Allowance {
            floor: Duration::from_secs(60),
            times: 10,
        };
        Self {
            gpu: allowance,
            cpu: allowance,
        }
    };
}

/// Which worker to run and how long to wait for it.
pub struct WorkerSetup {
    pub launcher: Box<dyn Launcher>,
    pub limits: Limits,
    pub patience: Patience,
    pub now: Now,
}

impl WorkerSetup {
    #[must_use]
    pub fn new(program: Program, patience: Patience) -> Self {
        Self {
            launcher: Box::new(program),
            limits: Limits::default(),
            patience,
            now: Arc::new(Instant::now),
        }
    }
}

/// Why a job has no answer, with the worker and the engine still told apart.
#[derive(Debug, thiserror::Error)]
enum Failure {
    #[error(transparent)]
    Worker(#[from] WorkerError),
    #[error(transparent)]
    Engine(SpeechError),
}

impl From<Failure> for SpeechError {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Engine(error) => error,
            Failure::Worker(WorkerError::Cancelled) => Self::Cancelled,
            Failure::Worker(error @ WorkerError::Unsendable { .. }) => Self::Failed {
                detail: error.to_string(),
            },
            Failure::Worker(error) => Self::EngineStopped {
                detail: error.to_string(),
            },
        }
    }
}

/// An engine in a worker.
pub(super) struct Client {
    supervisor: Supervisor,
    patience: Patience,
    load: Load<Value>,
    /// Where the model of the current worker runs, once it says so.
    on_gpu: Option<bool>,
}

impl Client {
    /// Loads the engine, and returns it with what it says about itself.
    pub(super) fn open<I: DeserializeOwned>(
        setup: WorkerSetup,
        load: &Load<impl Serialize>,
        cancel: &Cancel,
    ) -> Result<(Self, I), SpeechError> {
        let config =
            serde_json::to_value(&load.config).map_err(|error| SpeechError::LoadFailed {
                detail: error.to_string(),
            })?;
        let load = Load {
            config,
            device: load.device,
        };
        let opening = Message::new(&load, Vec::new()).map_err(Failure::from)?;
        let mut client = Self {
            supervisor: Supervisor::new(setup.launcher, setup.limits, setup.now, opening),
            patience: setup.patience,
            load,
            on_gpu: None,
        };
        let info = match client.try_open(cancel) {
            Err(failure) if client.give_up_gpu(&failure)? => client.try_open(cancel)?,
            other => other?,
        };
        Ok((client, info))
    }

    /// Runs one job. `sound` is how long its sound is, for the deadline.
    ///
    /// When the GPU fails, the job is tried once more on the CPU, unless part of the answer was
    /// already handed over. The CPU is kept from then on.
    pub(super) fn run<A: DeserializeOwned>(
        &mut self,
        message: &Message,
        sound: Duration,
        cancel: &Cancel,
        on_part: &mut dyn FnMut(Message) -> ControlFlow<()>,
    ) -> Result<(A, Vec<u8>), SpeechError> {
        let mut answered = false;
        let mut watched = |part| {
            answered = true;
            on_part(part)
        };
        let answer = match self.try_run(message, sound, cancel, &mut watched) {
            Err(failure) if self.give_up_gpu(&failure)? && !answered => {
                self.try_run(message, sound, cancel, on_part)?
            }
            other => other?,
        };
        Ok(answer)
    }

    /// Starts the worker if there is none, without waiting for the model to load.
    pub(super) fn prepare(&mut self) -> Result<(), SpeechError> {
        Ok(self.supervisor.prepare().map_err(Failure::from)?)
    }

    pub(super) fn end_if_idle(&mut self) -> bool {
        self.supervisor.end_if_idle()
    }

    pub(super) fn device(&self) -> Device {
        self.load.device
    }

    fn try_open<I: DeserializeOwned>(&mut self, cancel: &Cancel) -> Result<I, Failure> {
        self.on_gpu = None;
        let answer = self.supervisor.open(&|| cancel.is_cancelled())?;
        match answer.read::<Result<Opened<I>, SpeechError>>()? {
            Ok(opened) => {
                self.on_gpu = Some(opened.on_gpu);
                Ok(opened.info)
            }
            Err(error) => {
                self.supervisor.end();
                Err(Failure::Engine(error))
            }
        }
    }

    fn try_run<A: DeserializeOwned>(
        &mut self,
        message: &Message,
        sound: Duration,
        cancel: &Cancel,
        on_part: &mut dyn FnMut(Message) -> ControlFlow<()>,
    ) -> Result<(A, Vec<u8>), Failure> {
        self.try_open::<IgnoredAny>(cancel)?;
        let allowance = match self.on_gpu {
            Some(true) => self.patience.gpu,
            _ => self.patience.cpu,
        };
        let answer = self.supervisor.run(Job {
            message,
            deadline: allowance.deadline(sound),
            cancelled: &|| cancel.is_cancelled(),
            on_part,
        })?;
        let said = answer
            .read::<Result<A, SpeechError>>()?
            .map_err(Failure::Engine)?;
        Ok((said, answer.into_body()))
    }

    /// Whether a GPU may be to blame for `failure`. If so, the next worker only uses the CPU.
    fn give_up_gpu(&mut self, failure: &Failure) -> Result<bool, SpeechError> {
        // A worker that did not get to say where it runs may have died starting the driver.
        let on_gpu = self.on_gpu.unwrap_or(self.load.device == Device::Auto);
        let blamed = match failure {
            Failure::Worker(error) => error.lost_worker(),
            Failure::Engine(error) => matches!(
                error,
                SpeechError::LoadFailed { .. } | SpeechError::Failed { .. }
            ),
        };
        if !(on_gpu && blamed && self.load.device == Device::Auto) {
            return Ok(false);
        }
        tracing::warn!(%failure, "an engine failed on the GPU, and goes on in the CPU");
        self.load.device = Device::CpuOnly;
        let opening = Message::new(&self.load, Vec::new()).map_err(Failure::from)?;
        self.supervisor.reopen_with(opening);
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_deadline_grows_with_the_sound_and_has_a_floor() {
        let gpu = Patience::TRANSCRIPTION.gpu;
        assert_eq!(gpu.deadline(Duration::ZERO), Duration::from_secs(60));
        assert_eq!(
            gpu.deadline(Duration::from_secs(30)),
            Duration::from_secs(300)
        );
        assert_eq!(gpu.deadline(Duration::MAX), Duration::MAX);
    }
}
