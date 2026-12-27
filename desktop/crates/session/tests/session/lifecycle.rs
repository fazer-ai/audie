//! Cancel, failures, stale results, losses, switching off and quitting.

use audie_session::Activation::{PushToTalk, Toggle};
use audie_session::Shortcut::{Cancel, Dictate, Read};
use audie_session::{Device, DictationEffect, Event, Notice, Permission, ReadingEffect, Status};

use crate::driver::{Driver, HOLD_OR_TOGGLE, finish};

#[test]
fn a_dictation_from_press_to_text() {
    let mut d = Driver::new(PushToTalk);
    d.press(0, Dictate);
    let run = d.run();
    assert_eq!(
        d.session.status(),
        Status::Recording {
            run,
            open: false,
            locked: false
        }
    );
    d.send(80, Event::RecordingStarted(run));
    assert_eq!(
        d.session.status(),
        Status::Recording {
            run,
            open: true,
            locked: false
        }
    );
    d.release(2000, Dictate);
    assert_eq!(d.tick(2050), finish(run));
    assert_eq!(d.drain(2500), []);
    assert_eq!(d.session.status(), Status::Idle);
}

#[test]
fn cancel_ends_what_is_active() {
    let mut d = Driver::new(Toggle);
    assert_eq!(d.press(0, Cancel), [], "nothing to cancel");

    d.external(100, Dictate);
    let run = d.run();
    assert_eq!(
        d.press(200, Cancel),
        [DictationEffect::DiscardRecording(run).into()]
    );

    d.external(300, Dictate);
    let run = d.run();
    d.external(400, Dictate);
    assert_eq!(
        d.press(500, Cancel),
        [DictationEffect::CancelTranscription(run).into()]
    );

    let run = d.start_reading(600);
    assert_eq!(
        d.press(700, Cancel),
        [ReadingEffect::StopReading(run).into()]
    );
    assert_eq!(d.session.status(), Status::Idle);
}

#[test]
fn cancel_during_insertion_drops_the_remembered_press() {
    let mut d = Driver::new(Toggle);
    let run = d.start_transcribing();
    d.send(200, Event::TranscriptReady(run));
    d.external(300, Dictate);
    assert_eq!(d.press(400, Cancel), []);
    assert_eq!(d.session.status(), Status::Idle);
    assert_eq!(d.send(500, Event::TextInserted(run)), []);
    assert_eq!(d.session.status(), Status::Idle);
}

#[test]
fn stale_results_do_not_touch_the_current_run() {
    let mut d = Driver::new(Toggle);
    let old = d.start_transcribing();
    d.press(200, Cancel);
    d.external(300, Dictate);
    d.external(400, Dictate);
    let new = d.run();
    for event in [
        Event::RecordingStarted(old),
        Event::RecordingFailed(old),
        Event::TranscriptReady(old),
        Event::TranscriptEmpty(old),
        Event::TranscriptFailed(old),
        Event::TextInserted(old),
        Event::InsertFailed(old),
    ] {
        assert_eq!(d.send(500, event), [], "{event:?}");
        assert_eq!(d.run(), new);
        d.assert_transcribing(false);
    }
}

#[test]
fn results_out_of_place_are_ignored() {
    let mut d = Driver::new(Toggle);
    d.external(0, Dictate);
    let run = d.run();
    assert_eq!(d.send(50, Event::TranscriptReady(run)), []);
    assert_eq!(d.send(50, Event::TextInserted(run)), []);
    d.assert_recording(true);
    d.external(100, Dictate);
    d.send(200, Event::TranscriptReady(run));
    assert_eq!(d.send(200, Event::TranscriptReady(run)), [], "inserts once");
}

#[test]
fn failed_start_rolls_back_to_idle() {
    let mut d = Driver::new(PushToTalk);
    d.press(0, Dictate);
    let run = d.run();
    assert_eq!(
        d.send(100, Event::RecordingFailed(run)),
        [Notice::RecordingFailed(run).into()]
    );
    assert_eq!(d.session.status(), Status::Idle);
    assert_eq!(d.release(500, Dictate), []);
    assert_eq!(d.due(), None);
}

#[test]
fn a_microphone_that_fails_after_a_short_press_ends_the_transcription() {
    let mut d = Driver::new(PushToTalk);
    let run = d.start_transcribing();
    assert_eq!(
        d.send(600, Event::RecordingFailed(run)),
        [
            DictationEffect::CancelTranscription(run).into(),
            Notice::RecordingFailed(run).into()
        ]
    );
    assert_eq!(d.session.status(), Status::Idle);
}

#[test]
fn a_failed_insertion_is_told() {
    let mut d = Driver::new(Toggle);
    let run = d.start_transcribing();
    d.send(200, Event::TranscriptReady(run));
    assert_eq!(
        d.send(300, Event::InsertFailed(run)),
        [Notice::InsertFailed(run).into()]
    );
    assert_eq!(d.session.status(), Status::Idle);
}

#[test]
fn losing_an_open_microphone_keeps_the_words() {
    let mut d = Driver::new(PushToTalk);
    d.press(0, Dictate);
    let run = d.run();
    d.send(80, Event::RecordingStarted(run));
    let [stop, transcribe] = finish(run);
    assert_eq!(
        d.send(900, Event::DeviceLost(Device::Microphone)),
        [stop, transcribe, Notice::MicrophoneLost(run).into()]
    );
    d.assert_transcribing(false);
}

#[test]
fn a_full_recording_ends_with_the_words_kept_and_says_so() {
    let mut d = Driver::new(Toggle);
    d.external(0, Dictate);
    let run = d.run();
    d.send(80, Event::RecordingStarted(run));
    let [stop, transcribe] = finish(run);
    assert_eq!(
        d.send(1_800_000, Event::RecordingFull),
        [stop, transcribe, Notice::RecordingFull(run).into()]
    );
    d.assert_transcribing(false);
    assert_eq!(d.send(1_800_100, Event::RecordingFull), []);
}

#[test]
fn a_silent_microphone_is_told_and_the_recording_goes_on() {
    let mut d = Driver::new(Toggle);
    d.external(0, Dictate);
    let run = d.run();
    d.send(80, Event::RecordingStarted(run));
    assert_eq!(
        d.send(2_100, Event::MicrophoneSilent),
        [Notice::MicrophoneSilent(run).into()]
    );
    d.assert_recording(true);
}

#[test]
fn losing_a_microphone_that_never_opened_ends_the_dictation() {
    let mut d = Driver::new(PushToTalk);
    d.press(0, Dictate);
    let run = d.run();
    assert_eq!(
        d.send(50, Event::DeviceLost(Device::Microphone)),
        [
            DictationEffect::DiscardRecording(run).into(),
            Notice::MicrophoneLost(run).into()
        ]
    );
    assert_eq!(d.session.status(), Status::Idle);
}

#[test]
fn losing_the_microphone_permission_throws_the_audio_away() {
    let lost = Event::PermissionLost(Permission::Microphone);
    let mut d = Driver::new(Toggle);
    assert_eq!(d.send(0, lost), [], "nothing was using it");
    d.external(100, Dictate);
    let run = d.run();
    assert_eq!(
        d.send(200, lost),
        [
            DictationEffect::DiscardRecording(run).into(),
            Notice::MicrophoneNotAllowed(run).into()
        ]
    );
    assert_eq!(d.session.status(), Status::Idle);
}

#[test]
fn a_transcription_survives_a_lost_permission_without_its_remembered_press() {
    for (permission, notice) in [
        (
            Permission::Microphone,
            Notice::MicrophoneNotAllowed as fn(_) -> _,
        ),
        (Permission::Shortcuts, Notice::ShortcutsLost),
    ] {
        let mut d = Driver::new(Toggle);
        let run = d.start_transcribing();
        d.external(200, Dictate);
        let lost = Event::PermissionLost(permission);
        assert_eq!(d.send(300, lost), [notice(run).into()]);
        assert_eq!(d.send(300, lost), []);
        assert_eq!(d.drain(400), []);
        assert_eq!(d.session.status(), Status::Idle);
    }
}

/// The release may never arrive, so the recording cannot wait for it.
#[test]
fn losing_the_shortcuts_ends_the_recording_with_its_words() {
    let mut d = Driver::new(HOLD_OR_TOGGLE);
    d.press(0, Dictate);
    let run = d.run();
    let [stop, transcribe] = finish(run);
    assert_eq!(
        d.send(900, Event::PermissionLost(Permission::Shortcuts)),
        [stop, transcribe, Notice::ShortcutsLost(run).into()]
    );
    // The key position is forgotten too, so the first press afterwards works.
    d.press(1000, Dictate);
    d.assert_transcribing(true);
}

#[test]
fn switching_dictation_off_closes_it() {
    let mut d = Driver::new(PushToTalk);
    d.press(0, Dictate);
    let run = d.run();
    assert_eq!(
        d.send(100, Event::DictationOff),
        [DictationEffect::DiscardRecording(run).into()]
    );
    assert_eq!(d.session.status(), Status::Idle);
    assert_eq!(d.send(110, Event::RecordingStarted(run)), []);
    assert_eq!(d.release(500, Dictate), []);
    assert_eq!(d.tick(550), []);

    let mut d = Driver::new(Toggle);
    let run = d.start_transcribing();
    d.external(200, Dictate);
    assert_eq!(
        d.send(300, Event::DictationOff),
        [DictationEffect::CancelTranscription(run).into()]
    );
    assert_eq!(d.send(400, Event::TranscriptReady(run)), []);
}

#[test]
fn quitting_closes_everything_for_good() {
    let mut d = Driver::new(Toggle);
    d.external(0, Dictate);
    let run = d.run();
    assert_eq!(
        d.send(100, Event::Quitting),
        [DictationEffect::DiscardRecording(run).into()]
    );
    assert_eq!(d.session.status(), Status::Closed);
    assert_eq!(d.external(200, Dictate), []);
    assert_eq!(d.external(200, Read), []);
    assert_eq!(d.send(200, Event::DictationOn(Toggle)), []);
    assert_eq!(d.send(200, Event::DictationOff), []);
    assert_eq!(d.send(200, Event::Quitting), []);
    assert_eq!(d.session.status(), Status::Closed);

    for mut d in [Driver::new(Toggle), Driver::dictation_off()] {
        let run = d.start_reading(0);
        assert_eq!(
            d.send(100, Event::Quitting),
            [ReadingEffect::StopReading(run).into()]
        );
    }
}
