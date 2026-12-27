//! handy-recorder whole, over the fake microphone it brings for tests.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use handy::testing::{FakeError, FakeMic};

use super::*;

fn config() -> handy::RecorderConfig {
    handy::RecorderConfig {
        sample_rate: Some(RECORDING_RATE),
        channels: handy::Channels::MixToMono,
        frames_per_chunk: Some(480),
        ..handy::RecorderConfig::default()
    }
}

struct Heard {
    pcm: Arc<Mutex<Vec<f32>>>,
    failures: mpsc::Receiver<CaptureFailure>,
}

fn record(mic: &FakeMic) -> (Box<dyn Microphone>, Heard) {
    let pcm = Arc::new(Mutex::new(Vec::new()));
    let (send, failures) = mpsc::channel();
    let heard = Arc::clone(&pcm);
    let capture = Capture {
        audio: Box::new(move |chunk| heard.lock().unwrap().extend_from_slice(chunk)),
        failed: Box::new(move |failure| send.send(failure).unwrap()),
    };
    let microphone = start(capture, |failed| {
        mic.open(config(), Some(failed), Duration::from_secs(10))
    })
    .unwrap();
    (microphone, Heard { pcm, failures })
}

#[test]
fn stereo_at_48_khz_arrives_as_one_channel_at_16_khz() {
    let mic = FakeMic::new(48_000, 2);
    let (microphone, heard) = record(&mic);
    // A device never waits, and a stop needs it to go on for a moment.
    let running = Arc::new(AtomicBool::new(true));
    let device = {
        let (mic, running) = (mic.clone(), Arc::clone(&running));
        std::thread::spawn(move || {
            // A steady sound in the left channel only: blocks may be dropped, since nothing here
            // keeps to real time, and that must not show in it.
            let block = [0.8, 0.0].repeat(960);
            let mut pushed = 0;
            while running.load(Ordering::Relaxed) {
                mic.push(&block);
                pushed += 960;
                std::thread::yield_now();
            }
            pushed
        })
    };
    while heard.pcm.lock().unwrap().len() < 16_000 {
        std::thread::yield_now();
    }
    assert_eq!(microphone.stop().failure, None);
    running.store(false, Ordering::Relaxed);
    let pushed = device.join().unwrap();
    let pcm = heard.pcm.lock().unwrap();
    // One in three, and the tail of the filter, which is 171 samples.
    assert!(pcm.len() <= pushed / 3 + 171, "{} of {pushed}", pcm.len());
    // The average of the two channels, once the filter has filled.
    assert!(pcm[4_000..12_000].iter().all(|s| (s - 0.4).abs() < 0.001));
}

#[test]
fn an_unplugged_microphone_reports_it_and_stop_says_it_again() {
    let mic = FakeMic::new(48_000, 1);
    let (microphone, heard) = record(&mic);
    mic.report_error(FakeError::DeviceNotAvailable);
    assert_eq!(
        heard.failures.recv_timeout(Duration::from_secs(10)),
        Ok(CaptureFailure::DeviceLost)
    );
    assert_eq!(microphone.stop().failure, Some(CaptureFailure::DeviceLost));
}

#[test]
fn closing_without_a_stop_releases_the_device() {
    let mic = FakeMic::new(48_000, 1);
    let (microphone, _heard) = record(&mic);
    assert!(mic.is_streaming());
    drop(microphone);
    assert!(!mic.is_streaming());
}

#[test]
fn a_busy_device_says_so() {
    let mic = FakeMic::new(48_000, 1);
    mic.fail_next_open(FakeError::DeviceBusy);
    let capture = Capture {
        audio: Box::new(|_| ()),
        failed: Box::new(|_| ()),
    };
    let refused = start(capture, |failed| {
        mic.open(config(), Some(failed), Duration::from_secs(10))
    });
    assert_eq!(refused.err(), Some(AudioError::DeviceBusy));
}

#[test]
fn the_question_of_the_system_is_never_shown() {
    use handy::Permission;

    let refusal = |permission| may_open(permission).err();
    assert_eq!(
        refusal(Permission::NotDetermined),
        Some(AudioError::PermissionNotAsked)
    );
    assert_eq!(
        refusal(Permission::Denied),
        Some(AudioError::PermissionDenied)
    );
    assert_eq!(refusal(Permission::Granted), None);
    assert_eq!(refusal(Permission::Unknown), None);
}
