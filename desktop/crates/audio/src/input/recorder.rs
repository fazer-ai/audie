use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use super::health::Health;
use super::{
    Capture, CaptureFailure, CaptureWarning, Level, Microphone, MicrophoneChoice,
    MicrophonePreference, Microphones, RECORDING_RATE, choose_microphone,
};
use crate::clock::{Clock, system_clock};
use crate::{AudioError, Device};

/// Records speech, one recording at a time. The microphone is open only during one.
#[derive(Clone)]
pub struct Recorder {
    microphones: Arc<dyn Microphones>,
    clock: Clock,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordOptions {
    pub microphone: MicrophonePreference,
    /// The recording keeps nothing after this, in case it was forgotten.
    pub limit: Duration,
}

impl Default for RecordOptions {
    fn default() -> Self {
        Self {
            microphone: MicrophonePreference::Automatic,
            limit: Duration::from_secs(30 * 60),
        }
    }
}

/// What happens during a recording. No `Debug`: it holds what the person said.
pub enum RecordingEvent<'a> {
    /// The next piece, of one channel at [`RECORDING_RATE`]. The first one means that the person is
    /// being heard, which with a headset is long after the microphone opened.
    Audio {
        pcm: &'a [f32],
        level: Level,
    },
    Warning(CaptureWarning),
    /// The limit was reached, and the rest is not kept.
    LimitReached,
    /// The microphone stopped by itself. [`Recording::stop`] still gives what it heard.
    Failed(CaptureFailure),
}

type Listener = Box<dyn FnMut(RecordingEvent<'_>) + Send>;

impl Recorder {
    #[must_use]
    pub fn new(microphones: Arc<dyn Microphones>) -> Self {
        Self::with_clock(microphones, system_clock())
    }

    pub(super) fn with_clock(microphones: Arc<dyn Microphones>, clock: Clock) -> Self {
        Self { microphones, clock }
    }

    pub fn devices(&self) -> Result<Vec<Device>, AudioError> {
        self.microphones.list()
    }

    /// Opens the microphone and records. It returns once the microphone is open, which can take
    /// seconds, so call it from a thread that may wait.
    ///
    /// `on_event` is called on the threads of the capture, one call at a time. It must return soon,
    /// or sound is lost, and it must not stop the recording by itself.
    pub fn start(
        &self,
        options: &RecordOptions,
        on_event: impl FnMut(RecordingEvent<'_>) + Send + 'static,
    ) -> Result<Recording, AudioError> {
        let devices = self.microphones.list()?;
        let choice =
            choose_microphone(&devices, &options.microphone).ok_or(AudioError::NoDevice)?;
        let limit = options.limit.as_secs_f64() * f64::from(RECORDING_RATE);
        let take = Arc::new(Mutex::new(Take {
            pcm: Vec::new(),
            limit: limit as usize,
            full: false,
            health: Health::default(),
            listener: Box::new(on_event),
        }));
        let audio = {
            let take = Arc::clone(&take);
            let clock = Arc::clone(&self.clock);
            move |pcm: &[f32]| lock(&take).add(pcm, clock())
        };
        let failed = {
            let take = Arc::clone(&take);
            move |failure| (lock(&take).listener)(RecordingEvent::Failed(failure))
        };
        let microphone = self.microphones.open(
            &choice.device,
            Capture {
                audio: Box::new(audio),
                failed: Box::new(failed),
            },
        )?;
        Ok(Recording {
            microphone,
            choice,
            take,
        })
    }
}

impl fmt::Debug for Recorder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Recorder")
    }
}

/// What was recorded so far.
struct Take {
    pcm: Vec<f32>,
    /// Samples to keep.
    limit: usize,
    full: bool,
    health: Health,
    listener: Listener,
}

impl Take {
    fn add(&mut self, pcm: &[f32], now: std::time::Instant) {
        if self.full {
            return;
        }
        let pcm = &pcm[..pcm.len().min(self.limit - self.pcm.len())];
        self.pcm.extend_from_slice(pcm);
        (self.listener)(RecordingEvent::Audio {
            pcm,
            level: Level::of(pcm),
        });
        if let Some(warning) = self.health.check(pcm, now) {
            (self.listener)(RecordingEvent::Warning(warning));
        }
        if self.pcm.len() == self.limit {
            self.full = true;
            (self.listener)(RecordingEvent::LimitReached);
        }
    }
}

/// A listener that panicked does not take the recording with it.
fn lock(take: &Mutex<Take>) -> MutexGuard<'_, Take> {
    take.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A recording in progress. Dropping it is [`discard`](Self::discard).
pub struct Recording {
    microphone: Box<dyn Microphone>,
    choice: MicrophoneChoice,
    take: Arc<Mutex<Take>>,
}

impl Recording {
    /// The microphone in use and why it was picked.
    #[must_use]
    pub fn microphone(&self) -> &MicrophoneChoice {
        &self.choice
    }

    /// Closes the microphone and gives what it heard, up to the last word. It waits for the system
    /// to hand over the end.
    #[must_use = "this is the only copy of what the person said"]
    pub fn stop(self) -> Recorded {
        let end = self.microphone.stop();
        Recorded {
            pcm: std::mem::take(&mut lock(&self.take).pcm),
            failure: end.failure,
            dropped_frames: end.dropped_frames,
        }
    }

    /// Closes the microphone and throws away what it heard. It waits for the system to close it.
    pub fn discard(self) {}
}

impl fmt::Debug for Recording {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Recording")
            .field("choice", &self.choice)
            .finish_non_exhaustive()
    }
}

/// What a recording gave. `Debug` says how much, never the sound.
#[derive(Clone, PartialEq)]
pub struct Recorded {
    /// One channel at [`RECORDING_RATE`].
    pub pcm: Vec<f32>,
    /// Why it ended before it was told to, if it did. The sound before that is good.
    pub failure: Option<CaptureFailure>,
    /// Frames lost in the middle, at the rate of the device.
    pub dropped_frames: u64,
}

impl fmt::Debug for Recorded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Recorded")
            .field("samples", &self.pcm.len())
            .field("failure", &self.failure)
            .field("dropped_frames", &self.dropped_frames)
            .finish()
    }
}
