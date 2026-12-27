//! The real devices of this computer. What is played is silence.

use std::sync::{Arc, mpsc};
use std::time::Duration;

use crate::{
    Connection, Outputs, PlayOptions, Player, PlayerEvent, Position, SystemMicrophones,
    SystemOutputs,
};

#[test]
#[ignore = "reads the devices of this computer: cargo test -p audie-audio lists_the_devices -- --ignored --nocapture"]
fn lists_the_devices() {
    let microphones = crate::Microphones::list(&SystemMicrophones).unwrap();
    for (kind, devices) in [
        ("output", SystemOutputs.list().unwrap()),
        ("microphone", microphones),
    ] {
        assert!(devices.iter().filter(|device| device.is_default).count() <= 1);
        for device in devices {
            println!("{kind}: {device:?}");
            if kind == "output" {
                SystemOutputs.open(Some(&device.id)).unwrap();
            }
        }
    }
}

/// Only on the speakers of the computer: opening a headset may take it from a phone.
#[test]
#[ignore = "opens the speakers, in silence: cargo test -p audie-audio plays_silence -- --ignored --nocapture"]
fn plays_silence_and_keeps_time() {
    let default = SystemOutputs.list().unwrap();
    let default = default.iter().find(|device| device.is_default).unwrap();
    if default.connection != Connection::BuiltIn {
        println!("skipped: the default output is not the one of the computer");
        return;
    }
    let player = Player::new(Arc::new(SystemOutputs));
    let (send, events) = mpsc::channel();
    let (playback, mut feed) = player
        .play(PlayOptions::default(), move |event| {
            send.send((event, std::time::Instant::now())).unwrap();
        })
        .unwrap();
    for _ in 0..2 {
        feed.segment().push(&[0.0; 24_000], 24_000).unwrap();
    }
    feed.finish();
    let wait = || events.recv_timeout(Duration::from_secs(20)).unwrap();
    let (started, from) = wait();
    assert_eq!(started, PlayerEvent::Started);
    let (finished, to) = wait();
    assert_eq!(finished, PlayerEvent::Finished);
    let took = to - from;
    println!("2 s of silence took {took:?}, position {playback:?}");
    assert!(took.abs_diff(Duration::from_secs(2)) < Duration::from_millis(200));
    assert!(matches!(
        playback.position(),
        Some(Position {
            segment: 1,
            sample: 24_000,
            ..
        })
    ));
}
