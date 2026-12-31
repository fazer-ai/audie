//! Reading, alone and against dictation.

use audie_session::Activation::{PushToTalk, Toggle};
use audie_session::Shortcut::{Cancel, Dictate, Pause, Read, ReadScreen};
use audie_session::{Device, DictationEffect, Event, Notice, ReadingEffect, Status};

use crate::driver::{Driver, start};

#[test]
fn a_second_read_press_stops_the_reading() {
    for started in [false, true] {
        let mut d = Driver::new(Toggle);
        d.press(0, Read);
        let run = d.run();
        assert_eq!(d.session.status(), Status::PreparingReading(run));
        if started {
            d.send(100, Event::SpeechStarted(run));
        }
        d.release(200, Read);
        assert_eq!(d.press(400, Read), [ReadingEffect::StopReading(run).into()]);
        assert_eq!(d.session.status(), Status::Idle);
    }
}

#[test]
fn a_part_of_the_screen_is_chosen_and_then_read() {
    let mut d = Driver::dictation_off();
    let effects = d.external(0, ReadScreen);
    let run = d.run();
    assert_eq!(effects, [ReadingEffect::StartReadingScreen(run).into()]);
    assert_eq!(d.session.status(), Status::ChoosingOnScreen(run));
    assert_eq!(d.external(100, Pause), [], "nothing to pause");
    assert_eq!(d.send(150, Event::DeviceLost(Device::Speaker)), []);
    assert_eq!(d.send(200, Event::ScreenChosen(run)), []);
    assert_eq!(d.session.status(), Status::PreparingReading(run));
    d.send(300, Event::SpeechStarted(run));
    assert_eq!(d.send(350, Event::ScreenChosen(run)), []);
    assert_eq!(d.session.status(), Status::Reading(run));
}

#[test]
fn choosing_a_part_of_the_screen_ends_by_any_way_out() {
    for way_out in [ReadScreen, Read, Cancel] {
        let mut d = Driver::dictation_off();
        d.external(0, ReadScreen);
        let run = d.run();
        assert_eq!(
            d.external(100, way_out),
            [ReadingEffect::StopReading(run).into()]
        );
        assert_eq!(d.session.status(), Status::Idle);
    }
    let mut d = Driver::dictation_off();
    d.external(0, ReadScreen);
    let run = d.run();
    assert_eq!(d.send(100, Event::SpeechFinished(run)), [], "gave up");
    assert_eq!(d.session.status(), Status::Idle);
}

#[test]
fn pause_and_resume_alternate_once_speech_started() {
    let mut d = Driver::dictation_off();
    assert_eq!(d.external(0, Pause), [], "nothing to pause");
    d.external(0, Read);
    let run = d.run();
    assert_eq!(d.external(100, Pause), [], "no sound yet");
    d.send(200, Event::SpeechStarted(run));
    assert_eq!(
        d.external(300, Pause),
        [ReadingEffect::PauseReading(run).into()]
    );
    assert_eq!(d.send(350, Event::SpeechStarted(run)), []);
    assert_eq!(d.session.status(), Status::ReadingPaused(run));
    assert_eq!(
        d.external(400, Pause),
        [ReadingEffect::ResumeReading(run).into()]
    );
    assert_eq!(d.session.status(), Status::Reading(run));
}

#[test]
fn a_reading_ends_by_itself_or_with_a_notice() {
    let mut d = Driver::dictation_off();
    let run = d.start_reading(0);
    assert_eq!(d.send(100, Event::SpeechFinished(run)), []);
    assert_eq!(d.session.status(), Status::Idle);
    let run = d.start_reading(200);
    assert_eq!(
        d.send(300, Event::SpeechFailed(run)),
        [Notice::SpeechFailed(run).into()]
    );
    assert_eq!(d.session.status(), Status::Idle);
}

#[test]
fn results_of_a_stopped_reading_do_not_touch_the_next_one() {
    let mut d = Driver::dictation_off();
    let old = d.start_reading(0);
    d.press(100, Cancel);
    d.external(200, Read);
    let new = d.run();
    assert_eq!(d.send(300, Event::SpeechStarted(old)), []);
    assert_eq!(d.session.status(), Status::PreparingReading(new));
    assert_eq!(d.send(300, Event::SpeechFinished(old)), []);
    assert_eq!(d.send(300, Event::SpeechFailed(old)), []);
    assert_eq!(d.run(), new);
}

#[test]
fn dictation_stops_the_reading_first_and_it_does_not_come_back() {
    let mut d = Driver::new(PushToTalk);
    let reading = d.start_reading(0);
    let effects = d.press(1000, Dictate);
    assert_eq!(
        effects,
        [
            ReadingEffect::StopReading(reading).into(),
            start(d.run())[0]
        ]
    );
    d.release(2000, Dictate);
    d.tick(2050);
    assert_eq!(d.drain(3000), []);
    assert_eq!(d.session.status(), Status::Idle);
}

#[test]
fn a_reading_stopped_by_a_recording_that_failed_stays_stopped() {
    let mut d = Driver::new(PushToTalk);
    d.start_reading(0);
    d.press(1000, Dictate);
    let run = d.run();
    assert_eq!(
        d.send(1100, Event::RecordingFailed(run)),
        [Notice::RecordingFailed(run).into()]
    );
    assert_eq!(d.session.status(), Status::Idle);
}

#[test]
fn reading_is_refused_during_a_whole_dictation() {
    let mut d = Driver::new(Toggle);
    d.external(0, Dictate);
    let run = d.run();
    let refused = [Notice::ReadingWhileDictating.into()];
    assert_eq!(d.external(100, Read), refused);
    d.assert_recording(true);
    d.external(200, Dictate);
    assert_eq!(d.external(300, Read), refused);
    d.send(400, Event::TranscriptReady(run));
    assert_eq!(d.external(500, Read), refused);
    assert_eq!(d.external(500, Pause), []);
    assert_eq!(d.session.status(), Status::Inserting { run, queued: false });
}

#[test]
fn losing_the_speaker_pauses_the_reading() {
    let mut d = Driver::new(Toggle);
    let run = d.start_reading(0);
    assert_eq!(
        d.send(100, Event::DeviceLost(Device::Speaker)),
        [
            ReadingEffect::PauseReading(run).into(),
            Notice::SpeakerLost(run).into()
        ]
    );
    assert_eq!(d.send(200, Event::DeviceLost(Device::Speaker)), []);
    assert_eq!(
        d.external(300, Pause),
        [ReadingEffect::ResumeReading(run).into()]
    );
}

#[test]
fn a_reading_with_no_speaker_to_start_on_pauses_and_says_so() {
    let mut d = Driver::new(Toggle);
    d.external(0, Read);
    let run = d.run();
    assert_eq!(d.session.status(), Status::PreparingReading(run));
    assert_eq!(
        d.send(3000, Event::DeviceLost(Device::Speaker)),
        [
            ReadingEffect::PauseReading(run).into(),
            Notice::SpeakerLost(run).into()
        ]
    );
    assert_eq!(d.session.status(), Status::ReadingPaused(run));
    assert_eq!(
        d.external(4000, Pause),
        [ReadingEffect::ResumeReading(run).into()]
    );
    d.send(4100, Event::SpeechStarted(run));
    assert_eq!(d.session.status(), Status::Reading(run));
}

#[test]
fn losing_the_microphone_does_not_touch_the_reading() {
    let mut d = Driver::new(Toggle);
    let run = d.start_reading(0);
    assert_eq!(d.send(100, Event::DeviceLost(Device::Microphone)), []);
    assert_eq!(d.session.status(), Status::Reading(run));
}

#[test]
fn with_dictation_off_a_dictate_press_only_tells_the_user() {
    let mut d = Driver::dictation_off();
    let run = d.start_reading(0);
    assert_eq!(d.press(100, Dictate), [Notice::DictationOff.into()]);
    assert_eq!(d.release(500, Dictate), []);
    assert_eq!(d.due(), None);
    assert_eq!(d.session.status(), Status::Reading(run));
}

#[test]
fn switching_dictation_on_and_off_keeps_the_reading() {
    let mut d = Driver::dictation_off();
    let run = d.start_reading(0);
    assert_eq!(d.send(100, Event::DictationOn(Toggle)), []);
    assert_eq!(d.session.status(), Status::Reading(run));
    assert_eq!(d.send(200, Event::DictationOff), []);
    assert_eq!(d.session.status(), Status::Reading(run));

    d.send(300, Event::DictationOn(Toggle));
    let effects = d.external(400, Dictate);
    assert_eq!(effects[1], DictationEffect::StartRecording(d.run()).into());
}
