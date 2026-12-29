use handy_recorder as handy;

use super::connection;
use crate::{
    AudioError, Capture, CaptureEnd, CaptureFailure, Connection, Device, DeviceId, Microphone,
    Microphones, RECORDING_RATE, TakeAudio,
};

/// The microphones of the computer, through handy-recorder.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemMicrophones;

impl Microphones for SystemMicrophones {
    fn list(&self) -> Result<Vec<Device>, AudioError> {
        let devices = handy::list_input_devices().map_err(|error| open_error(&error))?;
        Ok(devices
            .into_iter()
            .filter(|device| !device.is_monitor)
            .map(|device| Device {
                connection: device
                    .id
                    .parse()
                    .map_or(Connection::Other, |id| connection::of(&id)),
                id: DeviceId::new(device.id),
                name: device.name,
                is_default: device.is_default,
                id_is_stable: device.id_is_stable,
            })
            .collect())
    }

    fn open(&self, device: &Device, capture: Capture) -> Result<Box<dyn Microphone>, AudioError> {
        may_open(permission())?;
        let config = handy::RecorderConfig {
            device: Some(device.id.as_str().to_owned()),
            sample_rate: Some(RECORDING_RATE),
            channels: handy::Channels::MixToMono,
            // 30 ms, the frame of the voice detector.
            frames_per_chunk: Some(RECORDING_RATE as usize * 30 / 1000),
            // A headset shared with a phone records silence until this computer plays something on
            // it.
            take_headset: device.connection == Connection::Bluetooth,
        };
        start(capture, |failed| {
            handy::Recorder::open_with_failure_handler(config, failed)
        })
    }
}

/// On Windows the library reads the switch of the desktop apps, which says nothing about the copy of
/// the Microsoft Store. The system refuses to open what it does not allow, so opening it tells.
fn permission() -> handy::Permission {
    if cfg!(windows) {
        return handy::Permission::Unknown;
    }
    handy::permission_status()
}

/// Opening the microphone without an answer to the question would show it.
fn may_open(permission: handy::Permission) -> Result<(), AudioError> {
    match permission {
        handy::Permission::NotDetermined => Err(AudioError::PermissionNotAsked),
        handy::Permission::Denied => Err(AudioError::PermissionDenied),
        // On some systems only opening it tells.
        _ => Ok(()),
    }
}

struct ToCapture(TakeAudio);

impl handy::Sink for ToCapture {
    fn process_chunk(&mut self, chunk: handy::AudioChunk<'_>) {
        // One channel, so a frame is a sample. The rest of the last chunk is padding.
        (self.0)(&chunk.samples[..chunk.valid_frames]);
    }
}

struct SystemMicrophone(handy::Recorder<ToCapture>);

type OnFailure = Box<dyn FnOnce(handy::Error) + Send>;

/// Opens a recorder with `open` and starts it.
fn start(
    capture: Capture,
    open: impl FnOnce(OnFailure) -> Result<handy::Recorder<ToCapture>, handy::Error>,
) -> Result<Box<dyn Microphone>, AudioError> {
    let Capture { audio, failed } = capture;
    let recorder =
        open(Box::new(move |error| failed(failure(&error)))).map_err(|error| open_error(&error))?;
    recorder
        .start(ToCapture(audio))
        .map_err(|refused| open_error(&refused.error))?;
    Ok(Box::new(SystemMicrophone(recorder)))
}

impl Microphone for SystemMicrophone {
    fn stop(self: Box<Self>) -> CaptureEnd {
        match self.0.stop() {
            Ok(stopped) => CaptureEnd {
                failure: match stopped.end_reason {
                    handy::EndReason::StopCalled => None,
                    handy::EndReason::RecorderFailed(error) => Some(failure(&error)),
                    handy::EndReason::SinkPanicked(_) => Some(CaptureFailure::Failed {
                        detail: "the listener panicked".to_owned(),
                    }),
                },
                dropped_frames: stopped.dropped_frames,
            },
            Err(error) => CaptureEnd {
                failure: Some(failure(&error)),
                dropped_frames: 0,
            },
        }
    }
}

fn open_error(error: &handy::Error) -> AudioError {
    use handy::ErrorKind;

    // Only in the log of who turns it on, since it may name the device.
    tracing::debug!(%error, "what the system said of the microphone");

    match error.kind() {
        ErrorKind::DeviceUnavailable | ErrorKind::DeviceLost => AudioError::NoDevice,
        ErrorKind::DeviceBusy => AudioError::DeviceBusy,
        ErrorKind::PermissionDenied => AudioError::PermissionDenied,
        ErrorKind::OpenTimedOut => AudioError::TimedOut,
        kind => AudioError::failed(describe(kind)),
    }
}

fn failure(error: &handy::Error) -> CaptureFailure {
    use handy::ErrorKind;

    match error.kind() {
        ErrorKind::DeviceLost | ErrorKind::StreamInvalidated => CaptureFailure::DeviceLost,
        ErrorKind::Stalled => CaptureFailure::Stalled,
        ErrorKind::NoAudio => CaptureFailure::NoSound,
        ErrorKind::PermissionDenied => CaptureFailure::PermissionDenied,
        kind => CaptureFailure::Failed {
            detail: describe(kind),
        },
    }
}

/// The kind alone: the message of the system may name the device.
fn describe(kind: handy::ErrorKind) -> String {
    format!("{kind:?}")
}

#[cfg(test)]
mod tests;
