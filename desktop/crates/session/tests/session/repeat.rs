//! Key auto-repeat, lost releases and external triggers. Partly ported from Handy.

use audie_session::Activation::{PushToTalk, Toggle};
use audie_session::Shortcut::{Cancel, Dictate, Pause, Read};
use audie_session::{Event, ReadingEffect, Status};

use crate::driver::{Driver, HOLD_OR_TOGGLE, finish};

/// Holds the dictation key as X11 reports it: a release and a press every 10 ms.
fn x11_repeat(d: &mut Driver, from: u64, to: u64) {
    for ms in (from..to).step_by(10) {
        assert_eq!(d.release(ms + 5, Dictate), []);
        assert_eq!(d.press(ms + 10, Dictate), []);
        assert_eq!(d.due(), None, "the press cancels the release");
    }
}

/// Handy #1539: each synthesized release used to stop the recording.
#[test]
fn x11_autorepeat_burst_does_not_toggle_recording() {
    for activation in [PushToTalk, Toggle, HOLD_OR_TOGGLE] {
        let mut d = Driver::new(activation);
        d.press(0, Dictate);
        let run = d.run();
        x11_repeat(&mut d, 0, 600);
        d.assert_recording(activation == Toggle);
        assert_eq!(d.run(), run);
    }
}

#[test]
fn genuine_release_after_grace_stops_recording_once() {
    for activation in [PushToTalk, HOLD_OR_TOGGLE] {
        let mut d = Driver::new(activation);
        d.press(0, Dictate);
        let run = d.run();
        x11_repeat(&mut d, 0, 600);
        assert_eq!(d.release(605, Dictate), []);
        assert_eq!(d.tick(655), finish(run), "one hold of 605 ms");
        assert_eq!(d.tick(700), []);
    }
}

/// macOS and Windows repeat only the press, 35 ms apart and after up to 2 s.
#[test]
fn repeated_presses_of_a_held_key_are_ignored() {
    for activation in [PushToTalk, Toggle, HOLD_OR_TOGGLE] {
        let mut d = Driver::new(activation);
        d.press(0, Dictate);
        for ms in (2000..6000).step_by(35) {
            assert_eq!(d.press(ms, Dictate), [], "{activation:?} at {ms} ms");
        }
        d.assert_recording(activation == Toggle);
    }
}

#[test]
fn a_held_read_or_pause_key_acts_once() {
    let mut d = Driver::dictation_off();
    d.press(0, Read);
    let run = d.run();
    for ms in (400..800).step_by(35) {
        assert_eq!(d.press(ms, Read), []);
    }
    d.send(900, Event::SpeechStarted(run));
    assert_eq!(
        d.press(1000, Pause),
        [ReadingEffect::PauseReading(run).into()]
    );
    assert_eq!(d.press(1400, Pause), []);
    assert_eq!(d.session.status(), Status::ReadingPaused(run));
}

/// The key is still down after Escape, and its repeats must not start another recording.
#[test]
fn a_key_still_held_after_cancel_does_not_start_again() {
    let mut d = Driver::new(PushToTalk);
    d.press(0, Dictate);
    d.press(500, Cancel);
    assert_eq!(d.press(535, Dictate), []);
    x11_repeat(&mut d, 540, 700);
    assert_eq!(d.release(710, Dictate), []);
    assert_eq!(d.tick(760), []);
    assert_eq!(d.session.status(), Status::Idle);
}

#[test]
fn a_bouncing_key_counts_once() {
    let mut d = Driver::new(Toggle);
    d.press(0, Dictate);
    d.release(3, Dictate);
    assert_eq!(d.press(5, Dictate), []);
    d.assert_recording(true);
}

#[test]
fn a_second_release_does_not_lengthen_the_hold() {
    let mut d = Driver::new(HOLD_OR_TOGGLE);
    d.press(0, Dictate);
    d.release(290, Dictate);
    d.release(320, Dictate);
    assert_eq!(d.due(), Some(340));
    d.tick(340);
    d.assert_recording(true);
}

#[test]
fn a_press_long_after_a_lost_release_is_believed() {
    let mut d = Driver::new(PushToTalk);
    d.press(0, Dictate);
    let run = d.run();
    assert_eq!(d.press(2499, Dictate), [], "may still be a slow repeat");
    assert_eq!(d.press(4999, Dictate), finish(run));
}

/// Escape is often bound only while something is active, so its release never arrives.
#[test]
fn cancel_works_twice_in_a_row_without_a_release() {
    let mut d = Driver::dictation_off();
    d.start_reading(0);
    d.press(100, Cancel);
    let run = d.start_reading(200);
    assert_eq!(
        d.press(300, Cancel),
        [ReadingEffect::StopReading(run).into()]
    );
}

/// External triggers may fire on both edges of a pedal, a few milliseconds apart. Dropping one
/// would leave a recording nobody stops.
#[test]
fn external_edges_close_together_are_not_dropped() {
    let mut d = Driver::new(PushToTalk);
    d.external(0, Dictate);
    let run = d.run();
    assert_eq!(d.external(5, Dictate), finish(run));
}
