/// Why a device could not be used. `detail` is for the log and never names the device.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AudioError {
    /// The device asked for is not there, or there is none at all.
    #[error("no audio device")]
    NoDevice,
    #[error("another app holds the device")]
    DeviceBusy,
    #[error("the system did not allow the microphone")]
    PermissionDenied,
    /// Opening the microphone now would show the system's question, which only the person starts.
    #[error("the microphone permission was never asked for")]
    PermissionNotAsked,
    #[error("the device did not open in time")]
    TimedOut,
    #[error("the audio system failed: {detail}")]
    Failed { detail: String },
}

impl AudioError {
    pub(crate) fn failed(detail: impl ToString) -> Self {
        Self::Failed {
            detail: detail.to_string(),
        }
    }

    /// The stable code the UI looks the sentence up by.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::NoDevice => "no_audio_device",
            Self::DeviceBusy => "audio_device_busy",
            Self::PermissionDenied => "microphone_denied",
            Self::PermissionNotAsked => "microphone_not_asked",
            Self::TimedOut => "audio_device_not_answering",
            Self::Failed { .. } => "audio_failed",
        }
    }
}
