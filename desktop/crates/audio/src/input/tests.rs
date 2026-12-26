use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use super::choose::{MicrophonePreference, MicrophoneReason, choose_microphone};
use super::{
    Capture, CaptureEnd, CaptureFailure, CaptureWarning, Level, Microphone, Microphones,
    RecordOptions, Recorder, RecordingEvent,
};
use crate::{AudioError, Connection, Device, DeviceId};

fn device(id: &str, connection: Connection, is_default: bool) -> Device {
    Device {
        id: DeviceId::new(id),
        name: format!("{id} of someone"),
        connection,
        is_default,
        id_is_stable: true,
    }
}

fn chosen(devices: &[Device], preference: &MicrophonePreference) -> (String, MicrophoneReason) {
    let choice = choose_microphone(devices, preference).unwrap();
    (choice.device.id.as_str().to_owned(), choice.reason)
}

#[test]
fn a_bluetooth_headset_gives_way_to_the_microphone_of_the_computer() {
    let headset = device("headset", Connection::Bluetooth, true);
    let own = device("own", Connection::BuiltIn, false);
    let webcam = device("webcam", Connection::Other, false);
    let all = [headset.clone(), webcam.clone(), own.clone()];
    let missing = MicrophonePreference::Device(DeviceId::new("gone"));

    assert_eq!(
        chosen(&all, &MicrophonePreference::Automatic),
        ("own".to_owned(), MicrophoneReason::AvoidsBluetooth)
    );
    assert_eq!(
        chosen(&all, &MicrophonePreference::SystemDefault),
        ("headset".to_owned(), MicrophoneReason::SystemDefault)
    );
    assert_eq!(
        chosen(&all, &MicrophonePreference::Device(DeviceId::new("webcam"))),
        ("webcam".to_owned(), MicrophoneReason::Preferred)
    );
    assert_eq!(
        chosen(&all, &missing),
        ("own".to_owned(), MicrophoneReason::PreferredMissing)
    );
    // A desktop computer has no microphone of its own, and a webcam may not face the person.
    assert_eq!(
        chosen(&[webcam, headset], &MicrophonePreference::Automatic),
        ("headset".to_owned(), MicrophoneReason::SystemDefault)
    );
    assert_eq!(
        choose_microphone(&[], &MicrophonePreference::Automatic),
        None
    );
}

#[test]
fn a_default_that_is_not_bluetooth_is_kept() {
    let all = [
        device("own", Connection::BuiltIn, false),
        device("desk", Connection::Other, true),
    ];
    assert_eq!(
        chosen(&all, &MicrophonePreference::Automatic),
        ("desk".to_owned(), MicrophoneReason::SystemDefault)
    );
}

#[derive(Clone, Default)]
struct FakeMicrophones(Arc<Mutex<Room>>);

#[derive(Default)]
struct Room {
    devices: Vec<Device>,
    capture: Option<Capture>,
    refuse: Option<AudioError>,
    end: CaptureEnd,
}

struct FakeMicrophone(Arc<Mutex<Room>>);

impl Microphone for FakeMicrophone {
    fn stop(self: Box<Self>) -> CaptureEnd {
        self.0.lock().unwrap().end.clone()
    }
}

impl Drop for FakeMicrophone {
    fn drop(&mut self) {
        self.0.lock().unwrap().capture = None;
    }
}

impl Microphones for FakeMicrophones {
    fn list(&self) -> Result<Vec<Device>, AudioError> {
        Ok(self.0.lock().unwrap().devices.clone())
    }

    fn open(&self, _: &Device, capture: Capture) -> Result<Box<dyn Microphone>, AudioError> {
        let mut room = self.0.lock().unwrap();
        if let Some(error) = room.refuse.clone() {
            return Err(error);
        }
        assert!(room.capture.is_none(), "one microphone at a time");
        room.capture = Some(capture);
        Ok(Box::new(FakeMicrophone(Arc::clone(&self.0))))
    }
}

/// An event with its sound left out.
#[derive(Debug, PartialEq)]
enum Seen {
    Audio(usize),
    Warning(CaptureWarning),
    LimitReached,
    Failed(CaptureFailure),
}

/// A recorder over a fake microphone and a clock moved by hand.
struct Stage {
    microphones: FakeMicrophones,
    now: Arc<Mutex<Instant>>,
    recorder: Recorder,
}

impl Stage {
    fn new() -> Self {
        let microphones = FakeMicrophones::default();
        microphones.0.lock().unwrap().devices = vec![device("own", Connection::BuiltIn, true)];
        let now = Arc::new(Mutex::new(Instant::now()));
        let clock = Arc::clone(&now);
        Self {
            recorder: Recorder::with_clock(
                Arc::new(microphones.clone()),
                Arc::new(move || *clock.lock().unwrap()),
            ),
            microphones,
            now,
        }
    }

    fn start(&self, options: &RecordOptions) -> (super::Recording, mpsc::Receiver<Seen>) {
        let (send, seen) = mpsc::channel();
        let recording = self
            .recorder
            .start(options, move |event| {
                send.send(match event {
                    RecordingEvent::Audio { pcm, .. } => Seen::Audio(pcm.len()),
                    RecordingEvent::Warning(warning) => Seen::Warning(warning),
                    RecordingEvent::LimitReached => Seen::LimitReached,
                    RecordingEvent::Failed(failure) => Seen::Failed(failure),
                })
                .unwrap();
            })
            .unwrap();
        (recording, seen)
    }

    /// `value` for as long as `heard`, which took `time` to arrive.
    fn hear(&self, value: f32, heard: Duration, time: Duration) {
        let samples = heard.as_millis() as usize * 16;
        *self.now.lock().unwrap() += time;
        let mut room = self.microphones.0.lock().unwrap();
        (room.capture.as_mut().unwrap().audio)(&vec![value; samples]);
    }
}

fn not_audio(seen: &mpsc::Receiver<Seen>) -> Vec<Seen> {
    seen.try_iter()
        .filter(|event| !matches!(event, Seen::Audio(_)))
        .collect()
}

const SECOND: Duration = Duration::from_secs(1);

#[test]
fn a_recording_gives_everything_it_heard_and_closes_the_microphone() {
    let stage = Stage::new();
    let (recording, seen) = stage.start(&RecordOptions::default());
    stage.hear(0.1, SECOND, SECOND);
    stage.hear(0.2, SECOND, SECOND);
    let recorded = recording.stop();
    assert_eq!(recorded.pcm.len(), 32_000);
    assert_eq!((recorded.pcm[0], recorded.pcm[31_999]), (0.1, 0.2));
    assert_eq!(
        (recorded.failure.clone(), recorded.dropped_frames),
        (None, 0)
    );
    assert_eq!(
        seen.try_iter().collect::<Vec<_>>(),
        [Seen::Audio(16_000), Seen::Audio(16_000)]
    );
    assert!(stage.microphones.0.lock().unwrap().capture.is_none());
    assert!(!format!("{recorded:?}").contains("0.1"));
}

#[test]
fn a_discarded_recording_closes_the_microphone() {
    let stage = Stage::new();
    let (recording, _seen) = stage.start(&RecordOptions::default());
    recording.discard();
    assert!(stage.microphones.0.lock().unwrap().capture.is_none());
}

#[test]
fn a_lost_microphone_is_told_at_once_and_what_it_heard_is_kept() {
    let stage = Stage::new();
    let (recording, seen) = stage.start(&RecordOptions::default());
    stage.hear(0.1, SECOND, SECOND);
    {
        let mut room = stage.microphones.0.lock().unwrap();
        room.end.failure = Some(CaptureFailure::DeviceLost);
        (room.capture.take().unwrap().failed)(CaptureFailure::DeviceLost);
    }
    assert_eq!(not_audio(&seen), [Seen::Failed(CaptureFailure::DeviceLost)]);
    let recorded = recording.stop();
    assert_eq!(recorded.pcm.len(), 16_000);
    assert_eq!(recorded.failure, Some(CaptureFailure::DeviceLost));
}

#[test]
fn a_microphone_that_does_not_open_says_why() {
    let stage = Stage::new();
    stage.microphones.0.lock().unwrap().refuse = Some(AudioError::PermissionNotAsked);
    let refused = stage.recorder.start(&RecordOptions::default(), |_| ());
    assert_eq!(refused.unwrap_err(), AudioError::PermissionNotAsked);

    stage.microphones.0.lock().unwrap().devices.clear();
    let refused = stage.recorder.start(&RecordOptions::default(), |_| ());
    assert_eq!(refused.unwrap_err(), AudioError::NoDevice);
}

#[test]
fn pure_silence_is_told_once_and_a_quiet_room_is_not() {
    let stage = Stage::new();
    let (_recording, seen) = stage.start(&RecordOptions::default());
    for _ in 0..5 {
        stage.hear(0.000_1, SECOND, SECOND);
    }
    stage.hear(0.0, SECOND, SECOND);
    assert_eq!(not_audio(&seen), []);
    for _ in 0..5 {
        stage.hear(0.0, SECOND, SECOND);
    }
    assert_eq!(not_audio(&seen), [Seen::Warning(CaptureWarning::Silence)]);
}

#[test]
fn sound_that_goes_missing_is_told_and_a_slow_start_is_not() {
    let stage = Stage::new();
    let (_recording, seen) = stage.start(&RecordOptions::default());
    stage.hear(0.1, SECOND, 8 * SECOND);
    for _ in 0..10 {
        stage.hear(0.1, SECOND, SECOND);
    }
    assert_eq!(not_audio(&seen), []);
    for _ in 0..10 {
        stage.hear(0.1, SECOND / 2, SECOND);
    }
    assert_eq!(
        not_audio(&seen),
        [Seen::Warning(CaptureWarning::MissingSound)]
    );
}

#[test]
fn a_forgotten_recording_stops_growing() {
    let stage = Stage::new();
    let (recording, seen) = stage.start(&RecordOptions {
        limit: 3 * SECOND / 2,
        ..RecordOptions::default()
    });
    for _ in 0..4 {
        stage.hear(0.1, SECOND, SECOND);
    }
    assert_eq!(
        seen.try_iter().collect::<Vec<_>>(),
        [Seen::Audio(16_000), Seen::Audio(8_000), Seen::LimitReached]
    );
    assert_eq!(recording.stop().pcm.len(), 24_000);
}

#[test]
fn the_meter_follows_the_ear() {
    let level = Level::of(&[0.5, -0.5, 0.5, -0.5]);
    assert_eq!((level.rms, level.peak), (0.5, 0.5));
    assert!((level.meter() - 0.9).abs() < 0.001);
    assert_eq!(Level::of(&[0.0; 10]).meter(), 0.0);
    assert_eq!(Level::of(&[]).meter(), 0.0);
    // -40 dB, a soft voice.
    assert!((Level::of(&[0.01; 10]).meter() - 1.0 / 3.0).abs() < 0.001);
}
