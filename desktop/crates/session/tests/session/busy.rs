//! A dictate press while the previous dictation is being transcribed. Ported from Handy.

use audie_session::Activation::{PushToTalk, Toggle};
use audie_session::Shortcut::{Cancel, Dictate, Read};
use audie_session::{DictationEffect, Event, Notice, Status};

use crate::driver::{Driver, HOLD_OR_TOGGLE, finish, start};

#[test]
fn press_during_transcription_starts_after_the_text_is_in_place() {
    for activation in [PushToTalk, Toggle, HOLD_OR_TOGGLE] {
        let mut d = Driver::new(activation);
        let run = d.start_transcribing();
        assert_eq!(d.press(200, Dictate), [], "remembered, not started");
        d.assert_transcribing(true);
        assert_eq!(
            d.send(300, Event::TranscriptReady(run)),
            [DictationEffect::InsertText(run).into()]
        );
        assert_eq!(d.session.status(), Status::Inserting { run, queued: true });
        let effects = d.send(400, Event::TextInserted(run));
        assert_ne!(d.run(), run);
        assert_eq!(effects, start(d.run()));
        d.assert_recording(activation == Toggle);
    }
}

#[test]
fn a_press_during_insertion_is_remembered_too() {
    let mut d = Driver::new(Toggle);
    let run = d.start_transcribing();
    d.send(200, Event::TranscriptReady(run));
    assert_eq!(d.press(300, Dictate), []);
    let effects = d.send(400, Event::TextInserted(run));
    assert_eq!(effects, start(d.run()));
}

#[test]
fn a_remembered_press_starts_even_if_the_previous_dictation_fails() {
    for (event, notice) in [
        (
            Event::TranscriptFailed as fn(_) -> _,
            Notice::TranscriptionFailed as fn(_) -> _,
        ),
        (Event::TranscriptEmpty, Notice::NothingHeard),
    ] {
        let mut d = Driver::new(Toggle);
        let run = d.start_transcribing();
        d.press(200, Dictate);
        let effects = d.send(300, event(run));
        assert_eq!(effects, [notice(run).into(), start(d.run())[0]]);
    }
}

#[test]
fn toggle_presses_alternate_remember_and_forget_while_busy() {
    let mut d = Driver::new(Toggle);
    d.start_transcribing();
    for (ms, queued) in [(200, true), (300, false), (400, true), (500, false)] {
        assert_eq!(d.press(ms, Dictate), []);
        assert_eq!(d.release(ms + 40, Dictate), []);
        d.assert_transcribing(queued);
    }
    assert_eq!(d.drain(600), []);
    assert_eq!(d.session.status(), Status::Idle);
}

#[test]
fn an_external_press_forgets_a_remembered_held_key() {
    let mut d = Driver::new(PushToTalk);
    d.start_transcribing();
    d.press(200, Dictate);
    d.external(300, Dictate);
    d.assert_transcribing(false);
}

#[test]
fn a_repeat_does_not_forget_a_remembered_held_key() {
    for activation in [PushToTalk, HOLD_OR_TOGGLE] {
        let mut d = Driver::new(activation);
        d.start_transcribing();
        d.press(200, Dictate);
        d.press(600, Dictate);
        d.assert_transcribing(true);
    }
}

#[test]
fn a_release_with_nothing_remembered_is_ignored() {
    for activation in [PushToTalk, Toggle, HOLD_OR_TOGGLE] {
        let mut d = Driver::new(activation);
        d.start_transcribing();
        assert_eq!(d.release(200, Dictate), []);
        assert_eq!(d.due(), None);
        d.assert_transcribing(false);
    }
}

#[test]
fn cancel_during_transcription_drops_remembered_press() {
    let mut d = Driver::new(PushToTalk);
    let run = d.start_transcribing();
    d.press(200, Dictate);
    assert_eq!(
        d.press(300, Cancel),
        [DictationEffect::CancelTranscription(run).into()]
    );
    assert_eq!(d.session.status(), Status::Idle);
    assert_eq!(d.send(400, Event::TranscriptReady(run)), [], "came late");
    assert_eq!(d.session.status(), Status::Idle);
}

/// Another shortcut neither takes the place of the remembered press nor changes its parity.
#[test]
fn a_different_shortcut_does_not_replace_the_remembered_press() {
    let mut d = Driver::new(Toggle);
    d.start_transcribing();
    d.external(200, Dictate);
    d.external(300, Read);
    d.assert_transcribing(true);
    d.external(400, Dictate);
    d.assert_transcribing(false);
}

#[test]
fn the_remembered_dictation_starts_and_not_a_later_shortcut() {
    let mut d = Driver::new(Toggle);
    d.start_transcribing();
    d.external(200, Dictate);
    d.external(300, Read);
    let effects = d.drain(400);
    assert_eq!(effects, start(d.run()));
}

#[test]
fn hold_or_toggle_tap_during_transcription_queues_locked_start() {
    let mut d = Driver::new(HOLD_OR_TOGGLE);
    d.start_transcribing();
    d.press(1000, Dictate);
    d.release(1100, Dictate);
    assert_eq!(d.tick(1150), []);
    let effects = d.drain(1200);
    assert_eq!(effects, start(d.run()));
    d.assert_recording(true);
}

#[test]
fn a_hold_completed_during_transcription_starts_nothing() {
    for activation in [PushToTalk, HOLD_OR_TOGGLE] {
        let mut d = Driver::new(activation);
        d.start_transcribing();
        d.press(1000, Dictate);
        d.release(1600, Dictate);
        assert_eq!(d.tick(1650), []);
        d.assert_transcribing(false);
        assert_eq!(d.drain(1700), []);
        assert_eq!(d.session.status(), Status::Idle);
    }
}

#[test]
fn push_to_talk_tap_during_transcription_starts_nothing() {
    let mut d = Driver::new(PushToTalk);
    d.start_transcribing();
    d.press(1000, Dictate);
    d.release(1040, Dictate);
    assert_eq!(d.tick(1090), []);
    assert_eq!(d.drain(1200), []);
}

#[test]
fn hold_or_toggle_two_taps_during_transcription_net_noop() {
    let mut d = Driver::new(HOLD_OR_TOGGLE);
    d.start_transcribing();
    d.press(1000, Dictate);
    d.release(1100, Dictate);
    d.tick(1150);
    d.assert_transcribing(true);

    d.press(1500, Dictate);
    d.assert_transcribing(false);
    d.release(1600, Dictate);
    assert_eq!(d.due(), None);
    assert_eq!(d.drain(1700), []);
}

/// The hold is measured from the real press, not from when the recording could start.
#[test]
fn a_remembered_press_measures_the_hold_from_the_real_press() {
    let mut d = Driver::new(HOLD_OR_TOGGLE);
    d.start_transcribing();
    d.press(1000, Dictate);
    assert_eq!(d.drain(1700).len(), 1);
    let run = d.run();
    d.release(1800, Dictate);
    assert_eq!(d.tick(1850), finish(run), "800 ms in all, 100 ms recording");
}

#[test]
fn a_transcription_that_ends_inside_the_release_grace_still_sees_a_tap() {
    let mut d = Driver::new(HOLD_OR_TOGGLE);
    d.start_transcribing();
    d.press(1000, Dictate);
    d.release(1100, Dictate);
    assert_eq!(d.drain(1120).len(), 1);
    d.assert_recording(false);
    assert_eq!(d.due(), Some(1150));
    assert_eq!(d.tick(1150), []);
    d.assert_recording(true);
}

#[test]
fn autorepeat_across_the_end_of_a_transcription_is_one_hold() {
    let mut d = Driver::new(HOLD_OR_TOGGLE);
    d.start_transcribing();
    d.press(1000, Dictate);
    for ms in (1000..1300).step_by(10) {
        d.release(ms + 5, Dictate);
        d.press(ms + 10, Dictate);
    }
    assert_eq!(d.drain(1300).len(), 1);
    let run = d.run();
    for ms in (1300..1400).step_by(10) {
        assert_eq!(d.release(ms + 5, Dictate), []);
        assert_eq!(d.press(ms + 10, Dictate), []);
    }
    d.release(1405, Dictate);
    assert_eq!(d.tick(1455), finish(run));
}
