//! How a recording ends in each activation. Ported from Handy.

use audie_session::Activation::{PushToTalk, Toggle};
use audie_session::Shortcut::{Cancel, Dictate, Read};
use audie_session::{Event, Status};

use crate::driver::{Driver, HOLD_OR_TOGGLE, finish, start};

#[test]
fn push_to_talk_short_press_still_stops_on_release() {
    let mut d = Driver::new(PushToTalk);
    let effects = d.press(0, Dictate);
    let run = d.run();
    assert_eq!(effects, start(run));

    assert_eq!(
        d.release(40, Dictate),
        [],
        "the release waits for its grace"
    );
    assert_eq!(d.due(), Some(90));
    assert_eq!(d.tick(90), finish(run));
    assert_eq!(d.due(), None);
}

#[test]
fn a_tick_before_the_due_time_does_nothing() {
    let mut d = Driver::new(PushToTalk);
    d.press(0, Dictate);
    d.release(400, Dictate);
    assert_eq!(d.tick(449), []);
    d.assert_recording(false);
}

/// The timer can lose the race with another event, or never fire at all.
#[test]
fn a_release_past_its_grace_counts_before_the_next_event() {
    let mut d = Driver::new(PushToTalk);
    d.press(0, Dictate);
    let run = d.run();
    d.release(400, Dictate);
    assert_eq!(d.press(1000, Dictate), finish(run));
    d.assert_transcribing(true);
}

#[test]
fn toggle_mode_ignores_release_and_stops_on_next_press() {
    let mut d = Driver::new(Toggle);
    d.press(0, Dictate);
    let run = d.run();
    d.assert_recording(true);
    assert_eq!(d.release(100, Dictate), []);
    assert_eq!(d.due(), None, "toggle never waits for a release");
    assert_eq!(d.release(3000, Dictate), []);
    assert_eq!(d.press(4000, Dictate), finish(run));
}

#[test]
fn hold_or_toggle_long_hold_stops_on_release() {
    let mut d = Driver::new(HOLD_OR_TOGGLE);
    d.press(0, Dictate);
    let run = d.run();
    assert_eq!(d.release(800, Dictate), []);
    assert_eq!(d.tick(850), finish(run));
    d.assert_transcribing(false);
}

/// The hold is measured to the release, not to the end of its grace.
#[test]
fn the_threshold_itself_is_a_hold_and_just_under_it_is_a_tap() {
    for (released, locked) in [(299, true), (300, false)] {
        let mut d = Driver::new(HOLD_OR_TOGGLE);
        d.press(0, Dictate);
        d.release(released, Dictate);
        d.tick(released + 50);
        assert_eq!(
            matches!(d.session.status(), Status::Recording { locked: true, .. }),
            locked,
            "released at {released} ms"
        );
    }
}

#[test]
fn hold_or_toggle_tap_locks_recording_until_next_press() {
    let mut d = Driver::new(HOLD_OR_TOGGLE);
    d.press(0, Dictate);
    let run = d.run();
    d.release(120, Dictate);
    assert_eq!(d.tick(170), []);
    d.assert_recording(true);

    assert_eq!(d.press(5000, Dictate), finish(run));
    // The release of the press that stopped it means nothing.
    assert_eq!(d.release(5080, Dictate), []);
    assert_eq!(d.drain(6000), []);
    assert_eq!(d.session.status(), Status::Idle);
}

/// Handy #2089: opening the microphone blocks the caller for longer than the threshold, and the
/// release is handled late but stamped with its own time.
#[test]
fn hold_or_toggle_tap_survives_a_slow_microphone() {
    let mut d = Driver::new(HOLD_OR_TOGGLE);
    d.press(0, Dictate);
    let run = d.run();
    assert_eq!(d.send(600, Event::RecordingStarted(run)), []);
    assert_eq!(d.release(150, Dictate), []);
    assert_eq!(d.tick(610), []);
    d.assert_recording(true);
    assert_eq!(d.press(5000, Dictate), finish(run));
}

#[test]
fn hold_or_toggle_locked_session_ignores_release() {
    let mut d = Driver::new(HOLD_OR_TOGGLE);
    d.press(0, Dictate);
    d.release(100, Dictate);
    d.tick(150);
    assert_eq!(d.release(900, Dictate), []);
    assert_eq!(d.due(), None);
    d.assert_recording(true);
}

#[test]
fn hold_or_toggle_cancel_clears_locked_session() {
    let mut d = Driver::new(HOLD_OR_TOGGLE);
    d.press(0, Dictate);
    let cancelled = d.run();
    d.release(100, Dictate);
    d.tick(150);
    d.press(1000, Cancel);
    assert_eq!(d.session.status(), Status::Idle);

    let effects = d.press(2000, Dictate);
    assert_eq!(effects, start(d.run()));
    assert_ne!(d.run(), cancelled);
    d.assert_recording(false);
}

/// Changing to toggle while the key is down must not leave the recording without an end.
#[test]
fn toggle_press_stops_recording_started_as_hold() {
    let mut d = Driver::new(HOLD_OR_TOGGLE);
    d.press(0, Dictate);
    let run = d.run();
    assert_eq!(d.send(500, Event::DictationOn(Toggle)), []);
    assert_eq!(d.release(1000, Dictate), []);
    assert_eq!(d.tick(1050), []);
    assert_eq!(d.press(2000, Dictate), finish(run));
}

#[test]
fn an_external_press_stops_a_recording_held_by_the_key() {
    let mut d = Driver::new(PushToTalk);
    d.press(0, Dictate);
    let run = d.run();
    assert_eq!(d.external(500, Dictate), finish(run));
}

/// Another shortcut does not touch the release that is waiting.
#[test]
fn press_for_a_different_shortcut_does_not_cancel_the_pending_release() {
    let mut d = Driver::new(PushToTalk);
    d.press(0, Dictate);
    let run = d.run();
    d.release(400, Dictate);
    d.press(420, Read);
    assert_eq!(d.due(), Some(450));
    assert_eq!(d.tick(450), finish(run));
}
