use std::sync::Arc;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Duration;

use audie_audio::{
    CaptureFailure, CaptureWarning, MicrophonePreference, RecordOptions, Recorder,
    Recording as Capture, RecordingEvent,
};
use audie_contract::AppError;
use audie_session::{Device, Event, Permission};

use crate::{Microphone, Recording, Reporter};

/// Gets how loud the person is, from 0 to 1, about thirty times a second. Runs on the thread of the
/// sound, so it has to return at once.
pub type OnLevel = Arc<dyn Fn(f32) + Send + Sync>;

/// The [`Microphone`] of the dictation over the recorder of `audie-audio`.
pub struct RecorderMicrophone {
    recorder: Recorder,
    preference: Box<dyn Fn() -> MicrophonePreference + Send>,
    on_level: OnLevel,
    reporter: Reporter,
    open: Option<Capture>,
}

/// From the open microphone to its first sound. A headset takes longer than a second.
const FIRST_SOUND: Duration = Duration::from_secs(5);

enum First {
    Sound,
    Failed(CaptureFailure),
}

impl RecorderMicrophone {
    pub fn new(
        recorder: Recorder,
        preference: Box<dyn Fn() -> MicrophonePreference + Send>,
        on_level: OnLevel,
        reporter: Reporter,
    ) -> Self {
        Self {
            recorder,
            preference,
            on_level,
            reporter,
            open: None,
        }
    }
}

impl Microphone for RecorderMicrophone {
    fn open(&mut self) -> Result<(), AppError> {
        let options = RecordOptions {
            microphone: (self.preference)(),
            ..RecordOptions::default()
        };
        let (tell, first) = channel();
        let mut listener = Listener {
            waiting: Some(tell),
            on_level: Arc::clone(&self.on_level),
            reporter: self.reporter.clone(),
        };
        let capture = self
            .recorder
            .start(&options, move |event| listener.hear(&event))
            .map_err(|error| {
                tracing::error!(%error, "the microphone did not open");
                AppError::new(error.code())
            })?;
        tracing::info!(reason = ?capture.microphone().reason, "the microphone is open");
        // The person is told to speak only once they are being heard.
        match first.recv_timeout(FIRST_SOUND) {
            Ok(First::Sound) => {
                self.open = Some(capture);
                Ok(())
            }
            Ok(First::Failed(failure)) => {
                capture.discard();
                Err(AppError::new(failure.code()))
            }
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {
                capture.discard();
                Err(AppError::new(CaptureFailure::NoSound.code()))
            }
        }
    }

    fn close(&mut self) -> Result<Recording, AppError> {
        let Some(capture) = self.open.take() else {
            return Err(AppError::new("recording_lost"));
        };
        let recorded = capture.stop();
        if recorded.dropped_frames > 0 {
            tracing::warn!(frames = recorded.dropped_frames, "sound was lost");
        }
        Ok(Recording(recorded.pcm))
    }

    fn discard(&mut self) {
        if let Some(capture) = self.open.take() {
            capture.discard();
        }
    }
}

struct Listener {
    /// Until the first news.
    waiting: Option<Sender<First>>,
    on_level: OnLevel,
    reporter: Reporter,
}

impl Listener {
    fn hear(&mut self, event: &RecordingEvent<'_>) {
        match event {
            RecordingEvent::Audio { level, .. } => {
                self.first(|| First::Sound);
                (self.on_level)(level.meter());
            }
            RecordingEvent::Warning(warning) => {
                tracing::warn!(?warning, "a poor recording");
                if *warning == CaptureWarning::Silence {
                    self.reporter.report(Event::MicrophoneSilent);
                }
            }
            RecordingEvent::LimitReached => {
                tracing::warn!("the recording is at its limit");
                self.reporter.report(Event::RecordingFull);
            }
            RecordingEvent::Failed(failure) => {
                tracing::error!(error = %failure, "the microphone stopped");
                if self.waiting.is_some() {
                    self.first(|| First::Failed(failure.clone()));
                    return;
                }
                self.reporter.report(match failure {
                    CaptureFailure::PermissionDenied => {
                        Event::PermissionLost(Permission::Microphone)
                    }
                    _ => Event::DeviceLost(Device::Microphone),
                });
            }
        }
    }

    fn first(&mut self, news: impl FnOnce() -> First) {
        if let Some(waiting) = self.waiting.take()
            && waiting.send(news()).is_err()
        {
            tracing::debug!("nobody waits for the microphone any more");
        }
    }
}
