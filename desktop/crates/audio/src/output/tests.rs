//! The whole player over a device that only plays when the test says so.

mod stage;

use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use stage::{FakeOutputs, Stage};

use super::player::handles;
use super::shared::Shared;
use super::worker::Next;
use crate::{AudioError, DeviceId, PlayOptions, PlayState, Player, PlayerEvent, PushError};

const MS: Duration = Duration::from_millis(1);

/// Sound in which every sample says its place.
fn ramp(samples: usize) -> Vec<f32> {
    (0..samples).map(place).collect()
}

fn place(sample: usize) -> f32 {
    sample as f32 / 1_000_000.0
}

const SPEAKERS: (&str, u32) = ("speakers", 48_000);
const HEADPHONES: (&str, u32) = ("headphones", 48_000);

#[test]
fn a_reading_plays_whole_and_says_when_it_starts_and_ends() {
    let outputs = FakeOutputs::with(&[SPEAKERS]);
    let mut stage = Stage::new(&outputs);
    stage.segment(&ramp(24_000), 48_000);
    stage.segment(&ramp(9_600), 48_000);
    stage.end();
    assert_eq!(stage.at(), None);

    let out = stage.play(48_000, 600 * MS);
    assert_eq!(stage.events(), [PlayerEvent::Started]);
    assert_eq!(stage.at(), Some((1, 4_800)));
    assert_eq!(out[12_000], place(12_000));
    assert_eq!(out[24_000 + 2_400], place(2_400));

    let rest = stage.play(48_000, 200 * MS);
    assert_eq!(rest.len(), 4_800, "the device closes with the last sound");
    assert_eq!(stage.events(), [PlayerEvent::Finished]);
    assert!(!outputs.is_running());
    assert_eq!(stage.at(), Some((1, 9_600)));
}

#[test]
fn segments_fade_where_they_meet() {
    let outputs = FakeOutputs::with(&[SPEAKERS]);
    let mut stage = Stage::new(&outputs);
    stage.segment(&vec![1.0; 4_800], 48_000);
    stage.segment(&vec![-1.0; 4_800], 48_000);
    stage.end();
    let out = stage.play(48_000, 200 * MS);
    let jump = out.windows(2).map(|pair| (pair[1] - pair[0]).abs());
    assert!(jump.fold(0.0, f32::max) < 0.01);
    assert_eq!((out[2_400], out[7_200]), (1.0, -1.0));
}

#[test]
fn a_segment_that_ran_dry_still_fades_when_it_ends() {
    let outputs = FakeOutputs::with(&[SPEAKERS]);
    let mut stage = Stage::new(&outputs);
    let mut feed = stage.feed.take().unwrap();
    let mut segment = feed.segment();
    segment.push(&vec![1.0; 24_000], 48_000).unwrap();
    // All but the last 5 ms, which wait to know whether they are the end.
    let out = stage.play(48_000, 600 * MS);
    assert_eq!((out[23_759], out[23_760]), (1.0, 0.0));
    drop(segment);
    let tail = stage.play(48_000, 10 * MS);
    assert!(tail[0] > 0.99 && tail[239] < 0.01);
    assert_eq!(stage.at(), Some((0, 24_000)));
}

#[test]
fn a_segment_that_does_not_fill_a_whole_frame_still_ends() {
    let outputs = FakeOutputs::with(&[("headset", 16_000)]);
    let mut stage = Stage::new(&outputs);
    stage.segment(&ramp(24_001), 48_000);
    stage.end();
    stage.play(16_000, 600 * MS);
    assert_eq!(stage.at(), Some((0, 24_001)));
    assert_eq!(
        stage.events(),
        [PlayerEvent::Started, PlayerEvent::Finished]
    );
}

#[test]
fn the_position_is_what_left_the_speaker_and_not_what_the_device_took() {
    let outputs = FakeOutputs::with(&[HEADPHONES]);
    let mut stage = Stage::new(&outputs);
    stage.delay = 200 * MS;
    stage.segment(&ramp(48_000), 24_000);

    stage.play(48_000, 200 * MS);
    assert_eq!((stage.at(), stage.events()), (None, vec![]));
    stage.play(48_000, 300 * MS);
    // 300 ms heard, at the rate of the voice.
    assert_eq!(stage.at(), Some((0, 7_200)));
    assert_eq!(stage.events(), [PlayerEvent::Started]);
    // Between two calls of the device it still moves.
    stage.pass(3 * MS);
    assert_eq!(stage.at(), Some((0, 7_272)));
}

#[test]
fn every_segment_keeps_its_own_rate() {
    let outputs = FakeOutputs::with(&[("speakers", 44_100)]);
    let mut stage = Stage::new(&outputs);
    stage.segment(&ramp(24_000), 24_000);
    stage.segment(&ramp(22_050), 22_050);
    stage.segment(&ramp(48_000), 48_000);
    stage.end();
    stage.play(44_100, 1_500 * MS);
    assert_eq!(stage.at(), Some((1, 11_025)));
    stage.play(44_100, 1_000 * MS);
    assert_eq!(stage.at(), Some((2, 24_000)));
    stage.play(44_100, 500 * MS);
    assert_eq!(stage.at(), Some((2, 48_000)));
    assert_eq!(
        stage.events(),
        [PlayerEvent::Started, PlayerEvent::Finished]
    );
}

#[test]
fn a_pause_is_silent_at_the_next_call_and_loses_nothing() {
    let outputs = FakeOutputs::with(&[SPEAKERS]);
    let mut stage = Stage::new(&outputs);
    stage.segment(&ramp(48_000), 48_000);
    stage.play(48_000, 100 * MS);

    stage.playback.pause();
    // The worker did not run: the gate alone makes the silence.
    let now = *stage.now.lock().unwrap();
    assert_eq!(outputs.call(480, now), [0.0; 480]);
    stage.play(48_000, 1_000 * MS);
    assert_eq!(stage.at(), Some((0, 4_800)));
    assert_eq!(stage.state(), PlayState::Paused);

    stage.playback.resume();
    assert_eq!(stage.play(48_000, 10 * MS)[0], place(4_800));
    assert_eq!(stage.at(), Some((0, 5_280)));
}

#[test]
fn a_stop_is_silent_at_the_next_call_and_ends_everything() {
    let outputs = FakeOutputs::with(&[SPEAKERS]);
    let mut stage = Stage::new(&outputs);
    stage.segment(&ramp(48_000), 48_000);
    stage.play(48_000, 100 * MS);
    stage.events();

    stage.playback.stop();
    let now = *stage.now.lock().unwrap();
    assert_eq!(outputs.call(480, now), [0.0; 480]);
    stage.playback.resume();
    assert_eq!(outputs.call(480, now), [0.0; 480], "a stop is for good");

    let mut segment = stage.feed.as_mut().unwrap().segment();
    assert_eq!(segment.push(&[0.1], 48_000), Err(PushError::Stopped));
    drop(segment);
    assert_eq!(stage.worker.tick(), Next::Done);
    drop(stage.worker);
    assert!(!outputs.is_running());
    assert_eq!(stage.events.try_iter().count(), 0);
}

#[test]
fn another_device_waits_for_the_person_and_goes_on_from_the_sample_that_was_heard() {
    let outputs = FakeOutputs::with(&[HEADPHONES]);
    let mut stage = Stage::new(&outputs);
    stage.delay = 100 * MS;
    stage.segment(&ramp(48_000), 48_000);
    stage.play(48_000, 500 * MS);
    assert_eq!(stage.at(), Some((0, 19_200)));

    outputs.plug(&[SPEAKERS]);
    outputs.fail();
    // It noticed at once, and nothing of it is for the loudspeaker until the person says so.
    let out = stage.play(48_000, 10 * MS);
    assert!(out.iter().all(|sample| *sample == 0.0));
    assert_eq!(stage.state(), PlayState::Paused);
    stage.playback.resume();
    // What the headphones had taken and not played is played again.
    let out = stage.play(48_000, 10 * MS);
    assert_eq!(out[0], place(19_200));
    assert_eq!(outputs.opened(), ["headphones", "speakers"]);
    assert_eq!(
        stage.events(),
        [
            PlayerEvent::Started,
            PlayerEvent::DeviceChanged { paused: true }
        ]
    );
    // Nothing new was heard yet, so the mark stays on the same word.
    assert_eq!(stage.at(), Some((0, 19_200)));
    stage.play(48_000, 190 * MS);
    assert_eq!(stage.at(), Some((0, 24_000)));
}

#[test]
fn another_default_with_the_first_one_still_there_goes_on_by_itself() {
    let outputs = FakeOutputs::with(&[SPEAKERS]);
    let mut stage = Stage::new(&outputs);
    stage.segment(&ramp(48_000), 48_000);
    stage.play(48_000, 100 * MS);
    outputs.plug(&[HEADPHONES, SPEAKERS]);
    outputs.fail();
    assert_eq!(stage.play(48_000, 10 * MS)[0], place(4_800));
    assert_eq!(outputs.opened(), ["speakers", "headphones"]);
    assert_eq!(
        stage.events(),
        [
            PlayerEvent::Started,
            PlayerEvent::DeviceChanged { paused: false }
        ]
    );
}

#[test]
fn headphones_that_open_once_more_on_their_way_out_still_pause() {
    let outputs = FakeOutputs::with(&[HEADPHONES]);
    let mut stage = Stage::new(&outputs);
    stage.segment(&ramp(48_000), 48_000);
    stage.play(48_000, 100 * MS);
    outputs.fail();
    stage.worker.tick();
    assert_eq!(outputs.opened(), ["headphones", "headphones"]);
    // Gone before they took any sound.
    outputs.plug(&[SPEAKERS]);
    outputs.fail();
    stage.worker.tick();
    stage.pass(Duration::from_secs(1));
    stage.worker.tick();
    assert_eq!(outputs.opened().last(), Some(&"speakers"));
    assert_eq!(stage.state(), PlayState::Paused);
    assert_eq!(
        stage.events().last(),
        Some(&PlayerEvent::DeviceChanged { paused: true })
    );
}

#[test]
fn a_sound_nobody_can_resume_does_not_stop_with_its_device() {
    let outputs = FakeOutputs::with(&[HEADPHONES]);
    let mut stage = Stage::unattended(&outputs);
    stage.segment(&ramp(48_000), 48_000);
    stage.play(48_000, 100 * MS);
    outputs.plug(&[SPEAKERS]);
    outputs.fail();
    assert_eq!(stage.play(48_000, 10 * MS)[0], place(4_800));
}

#[test]
fn a_device_at_another_rate_goes_on_from_the_same_sample() {
    let outputs = FakeOutputs::with(&[HEADPHONES]);
    let mut stage = Stage::new(&outputs);
    stage.segment(&ramp(24_000), 24_000);
    stage.play(48_000, 500 * MS);
    outputs.plug(&[("speakers", 16_000)]);
    outputs.fail();
    stage.worker.tick();
    stage.playback.resume();
    let out = stage.play(16_000, 100 * MS);
    assert_eq!(stage.at(), Some((0, 14_400)));
    // 50 ms in, at 16 kHz.
    assert!((out[800] - place(13_200)).abs() < 1e-4, "{}", out[800]);
}

#[test]
fn a_device_that_went_silent_is_replaced() {
    let outputs = FakeOutputs::with(&[HEADPHONES]);
    let mut stage = Stage::new(&outputs);
    stage.segment(&ramp(48_000), 48_000);
    stage.play(48_000, 100 * MS);
    stage.pass(Duration::from_secs(4));
    stage.worker.tick();
    assert_eq!(outputs.opened().len(), 1);
    stage.pass(Duration::from_secs(2));
    stage.worker.tick();
    assert_eq!(outputs.opened().len(), 2);
    stage.playback.resume();
    assert_eq!(stage.play(48_000, 10 * MS)[0], place(4_800));
}

#[test]
fn headphones_taken_off_during_a_pause_do_not_ask_for_a_second_go() {
    let outputs = FakeOutputs::with(&[HEADPHONES]);
    let mut stage = Stage::new(&outputs);
    stage.segment(&ramp(48_000), 48_000);
    stage.play(48_000, 100 * MS);
    stage.playback.pause();
    stage.worker.tick();
    outputs.plug(&[SPEAKERS]);
    outputs.fail();
    stage.worker.tick();
    stage.playback.resume();
    assert_eq!(stage.play(48_000, 10 * MS)[0], place(4_800));
    assert_eq!(
        stage.events(),
        [
            PlayerEvent::Started,
            PlayerEvent::DeviceChanged { paused: false }
        ]
    );
}

#[test]
fn without_a_device_it_waits_then_pauses_and_resumes_in_place() {
    let outputs = FakeOutputs::with(&[SPEAKERS]);
    let mut stage = Stage::new(&outputs);
    stage.segment(&ramp(48_000), 48_000);
    stage.play(48_000, 100 * MS);
    stage.events();

    outputs.plug(&[]);
    outputs.fail();
    assert_eq!(stage.worker.tick(), Next::Wait(Some(500 * MS)));
    assert_eq!(stage.state(), PlayState::Waiting);
    for _ in 0..4 {
        stage.pass(500 * MS);
        stage.worker.tick();
    }
    assert_eq!(stage.events(), []);
    stage.pass(500 * MS);
    assert_eq!(stage.worker.tick(), Next::Wait(None));
    assert_eq!(
        stage.events(),
        [PlayerEvent::Interrupted(AudioError::NoDevice)]
    );
    assert_eq!(stage.state(), PlayState::Paused);

    outputs.plug(&[SPEAKERS]);
    stage.worker.tick();
    assert_eq!(outputs.opened().len(), 1, "a pause opens nothing");
    stage.playback.resume();
    assert_eq!(stage.play(48_000, 10 * MS)[0], place(4_800));
}

#[test]
fn a_pause_while_there_is_no_device_waits_for_the_person() {
    let outputs = FakeOutputs::with(&[]);
    let mut stage = Stage::new(&outputs);
    stage.segment(&ramp(48_000), 48_000);
    assert_eq!(stage.worker.tick(), Next::Wait(Some(500 * MS)));
    stage.playback.pause();
    stage.pass(Duration::from_secs(1));
    assert_eq!(stage.worker.tick(), Next::Wait(None));
}

#[test]
fn a_device_that_dies_as_it_opens_is_not_opened_forever() {
    let outputs = FakeOutputs::with(&[SPEAKERS]);
    let mut stage = Stage::new(&outputs);
    stage.segment(&ramp(48_000), 48_000);
    for _ in 0..6 {
        stage.worker.tick();
        outputs.fail();
        stage.worker.tick();
        stage.pass(500 * MS);
    }
    assert_eq!(stage.worker.tick(), Next::Wait(None));
    assert_eq!(outputs.opened().len(), 6);
    assert!(matches!(
        stage.events().last(),
        Some(PlayerEvent::Interrupted(AudioError::Failed { .. }))
    ));
}

#[test]
fn the_chosen_device_is_used_and_gives_way_to_the_default_one() {
    let outputs = FakeOutputs::with(&[SPEAKERS, HEADPHONES]);
    let mut stage = Stage::with_device(&outputs, Some(DeviceId::new("headphones")));
    stage.segment(&ramp(48_000), 48_000);
    stage.play(48_000, 100 * MS);
    outputs.plug(&[SPEAKERS]);
    outputs.fail();
    stage.play(48_000, 100 * MS);
    assert_eq!(outputs.opened(), ["headphones", "speakers"]);
}

#[test]
fn the_device_opens_only_when_there_is_enough_to_play() {
    let outputs = FakeOutputs::with(&[SPEAKERS]);
    let mut stage = Stage::new(&outputs);
    let mut feed = stage.feed.take().unwrap();
    let mut segment = feed.segment();
    segment.push(&ramp(9_600), 48_000).unwrap();
    assert_eq!(stage.worker.tick(), Next::Wait(None));
    assert!(!outputs.is_running());
    segment.push(&ramp(9_600), 48_000).unwrap();
    stage.worker.tick();
    assert!(outputs.is_running());
}

#[test]
fn a_slow_engine_leaves_silence_and_the_position_waits() {
    let outputs = FakeOutputs::with(&[SPEAKERS]);
    let mut stage = Stage::new(&outputs);
    stage.segment(&ramp(4_800), 48_000);
    stage.play(48_000, 500 * MS);
    assert_eq!(stage.at(), Some((0, 4_800)));
    assert_eq!(stage.state(), PlayState::Waiting);
    stage.segment(&ramp(4_800), 48_000);
    stage.play(48_000, 50 * MS);
    assert_eq!(stage.at(), Some((1, 2_400)));
    assert_eq!(stage.events(), [PlayerEvent::Started]);
}

#[test]
fn a_reading_without_sound_ends_without_opening_a_device() {
    let outputs = FakeOutputs::with(&[SPEAKERS]);
    let mut stage = Stage::new(&outputs);
    stage.segment(&[], 48_000);
    stage.segment(&[], 24_000);
    stage.end();
    assert_eq!(stage.worker.tick(), Next::Done);
    assert_eq!(stage.events(), [PlayerEvent::Finished]);
    assert!(outputs.opened().is_empty());
}

#[test]
fn a_segment_refuses_another_rate() {
    let outputs = FakeOutputs::with(&[SPEAKERS]);
    let mut stage = Stage::new(&outputs);
    let mut segment = stage.feed.as_mut().unwrap().segment();
    assert_eq!(segment.push(&[0.0], 0), Err(PushError::InvalidRate));
    segment.push(&[0.0], 24_000).unwrap();
    assert_eq!(segment.push(&[0.0], 48_000), Err(PushError::InvalidRate));
}

/// On the real thread: the device is called until everything came out.
#[test]
fn a_long_reading_waits_for_room_and_plays_to_the_end() {
    let outputs = FakeOutputs::with(&[SPEAKERS]);
    let time = Arc::new(Mutex::new(Instant::now()));
    let clock = Arc::clone(&time);
    let player = Player::with_clock(
        Arc::new(outputs.clone()),
        Arc::new(move || *clock.lock().unwrap()),
    );
    let (send, events) = mpsc::channel();
    let options = PlayOptions {
        ahead: Duration::from_secs(1),
        ..PlayOptions::default()
    };
    let (playback, mut feed) = player
        .play(options, move |event| send.send(event).unwrap())
        .unwrap();
    let (pushed, pushes) = mpsc::channel();
    let engine = std::thread::spawn(move || {
        for _ in 0..20 {
            feed.segment().push(&ramp(24_000), 48_000).unwrap();
            pushed.send(()).unwrap();
        }
    });
    let mut done = 0;
    let finished = loop {
        let now = *time.lock().unwrap();
        outputs.call(480, now);
        done += pushes.try_iter().count();
        // At most what fits, one piece over it, and one that is on its way.
        let heard = playback.position().map_or(0, |at| at.segment);
        assert!(done <= heard + 5, "{done} pushed with {heard} heard");
        *time.lock().unwrap() += 10 * MS;
        match events.recv_timeout(MS) {
            Ok(PlayerEvent::Finished) => break true,
            Err(mpsc::RecvTimeoutError::Disconnected) => break false,
            Ok(_) | Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    };
    assert!(finished);
    engine.join().unwrap();
    assert_eq!(playback.position().unwrap().segment, 19);
}

#[test]
fn a_stop_releases_a_push_that_waits() {
    let shared = Arc::new(Shared::new(Arc::new(Instant::now), 500 * MS));
    let (playback, mut feed) = handles(Arc::clone(&shared));
    let engine = std::thread::spawn(move || feed.segment().push(&ramp(480_000), 48_000));
    // Nothing plays, so once it is full the push can only end by the stop.
    while shared.lock().queue.waiting_secs() < 0.5 {
        std::thread::yield_now();
    }
    playback.stop();
    assert_eq!(engine.join().unwrap(), Err(PushError::Stopped));
}
