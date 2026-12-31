//! Rules that hold for any sequence of events, checked against a model of the machine around the
//! session: which microphone and which speech are really open.

use std::time::Duration;

use audie_session::Activation::{PushToTalk, Toggle};
use audie_session::{
    Activation, Device, DictationEffect, Effect, Event, Permission, ReadingEffect, RunId, Shortcut,
    Source, Status,
};
use proptest::prelude::*;

use crate::driver::{Driver, HOLD_OR_TOGGLE};

/// An event before it is known which runs exist.
#[derive(Debug, Clone)]
enum Input {
    Plain(Event),
    /// A result for the run started this many runs ago, zero being the last one.
    Result(fn(RunId) -> Event, usize),
    /// The caller coming back exactly when it was told to.
    Due,
}

fn activation() -> impl Strategy<Value = Activation> {
    prop_oneof![Just(PushToTalk), Just(Toggle), Just(HOLD_OR_TOGGLE)]
}

fn shortcut() -> impl Strategy<Value = Shortcut> {
    prop_oneof![
        5 => Just(Shortcut::Dictate),
        3 => Just(Shortcut::Read),
        2 => Just(Shortcut::ReadScreen),
        1 => Just(Shortcut::Pause),
        1 => Just(Shortcut::Cancel),
    ]
}

fn result() -> impl Strategy<Value = fn(RunId) -> Event> {
    prop::sample::select(vec![
        Event::RecordingStarted as fn(RunId) -> Event,
        Event::RecordingFailed,
        Event::TranscriptReady,
        Event::TranscriptEmpty,
        Event::TranscriptFailed,
        Event::TextInserted,
        Event::InsertFailed,
        Event::ScreenChosen,
        Event::SpeechStarted,
        Event::SpeechFinished,
        Event::SpeechFailed,
    ])
}

fn input() -> impl Strategy<Value = Input> {
    let source = prop_oneof![3 => Just(Source::Key), 1 => Just(Source::External)];
    let rare = prop_oneof![
        Just(Event::DictationOff),
        activation().prop_map(Event::DictationOn),
        activation().prop_map(Event::DictationOn),
        Just(Event::PermissionLost(Permission::Microphone)),
        Just(Event::PermissionLost(Permission::Shortcuts)),
        Just(Event::DeviceLost(Device::Microphone)),
        Just(Event::DeviceLost(Device::Speaker)),
        Just(Event::RecordingFull),
        Just(Event::MicrophoneSilent),
    ];
    prop_oneof![
        40 => (shortcut(), source)
            .prop_map(|(shortcut, source)| Input::Plain(Event::Pressed { shortcut, source })),
        20 => shortcut().prop_map(|shortcut| Input::Plain(Event::Released(shortcut))),
        // Mostly the current run, sometimes an old one.
        40 => (result(), prop_oneof![4 => Just(0_usize), 1 => 1..4_usize])
            .prop_map(|(result, age)| Input::Result(result, age)),
        10 => Just(Input::Due),
        5 => Just(Input::Plain(Event::Tick)),
        12 => rare.prop_map(Input::Plain),
        1 => Just(Input::Plain(Event::Quitting)),
    ]
}

/// Gaps around the grace period, the hold threshold and the lost release.
fn gap() -> impl Strategy<Value = u64> {
    prop_oneof![5 => 0..60_u64, 3 => 60..500_u64, 1 => 500..4000_u64]
}

fn sequence() -> impl Strategy<Value = Vec<(u64, Input)>> {
    prop::collection::vec((gap(), input()), 0..80)
}

fn is_transcript(event: Event) -> bool {
    matches!(
        event,
        Event::TranscriptReady(_) | Event::TranscriptEmpty(_) | Event::TranscriptFailed(_)
    )
}

/// The world outside: executes the effects and checks each one makes sense.
struct World {
    driver: Driver,
    now: u64,
    dictation_on: bool,
    closed: bool,
    runs: Vec<RunId>,
    microphone: Option<RunId>,
    transcription: Option<RunId>,
    speech: Option<RunId>,
}

impl World {
    fn new(dictation: Option<Activation>) -> Self {
        Self {
            driver: dictation.map_or_else(Driver::dictation_off, Driver::new),
            now: 0,
            dictation_on: dictation.is_some(),
            closed: false,
            runs: Vec::new(),
            microphone: None,
            transcription: None,
            speech: None,
        }
    }

    fn play(&mut self, sequence: Vec<(u64, Input)>) -> Result<(), TestCaseError> {
        for (gap, input) in sequence {
            self.now += gap;
            let event = match input {
                Input::Plain(event) => event,
                Input::Result(result, age) => {
                    let Some(run) = self.runs.iter().rev().nth(age) else {
                        continue;
                    };
                    let event = result(*run);
                    // Nobody transcribes a recording that is still going on.
                    if is_transcript(event) && self.microphone == Some(*run) {
                        continue;
                    }
                    event
                }
                Input::Due => {
                    let Some(due) = self.driver.due() else {
                        continue;
                    };
                    self.now = self.now.max(due);
                    Event::Tick
                }
            };
            self.send(event)?;
        }
        Ok(())
    }

    fn send(&mut self, event: Event) -> Result<(), TestCaseError> {
        if let Event::SpeechFinished(run) | Event::SpeechFailed(run) = event {
            self.speech.take_if(|open| *open == run);
        }
        if let Event::TranscriptReady(run)
        | Event::TranscriptEmpty(run)
        | Event::TranscriptFailed(run) = event
        {
            self.transcription.take_if(|open| *open == run);
        }
        let effects = self.driver.send(self.now, event);
        let was_off = !self.dictation_on;
        match event {
            Event::DictationOn(_) if !self.closed => self.dictation_on = true,
            Event::DictationOff => self.dictation_on = false,
            _ => {}
        }
        prop_assert!(
            !self.closed || effects.is_empty(),
            "an effect after quitting"
        );
        for effect in effects {
            match effect {
                Effect::Dictation(effect) => {
                    prop_assert!(!was_off, "{effect:?} with dictation off");
                    self.run_dictation(effect)?;
                }
                Effect::Reading(effect) => self.run_reading(effect)?,
                Effect::Notify(_) => {}
            }
            prop_assert!(
                self.microphone.is_none() || self.speech.is_none(),
                "recording and reading at once, after {effect:?}"
            );
        }
        // Only now, because a release that was due may still ask to stop a microphone that broke.
        if let Event::RecordingFailed(run) = event {
            self.microphone.take_if(|open| *open == run);
        }
        self.closed |= event == Event::Quitting;
        self.check()
    }

    fn run_dictation(&mut self, effect: DictationEffect) -> Result<(), TestCaseError> {
        match effect {
            DictationEffect::StartRecording(run) => {
                prop_assert_eq!(self.microphone.replace(run), None);
                prop_assert_eq!(self.transcription, None);
                self.new_run(run)?;
            }
            DictationEffect::StopRecording(run) | DictationEffect::DiscardRecording(run) => {
                prop_assert_eq!(self.microphone.take(), Some(run));
            }
            DictationEffect::Transcribe(run) => {
                prop_assert_eq!(self.transcription.replace(run), None);
            }
            DictationEffect::CancelTranscription(run) => {
                prop_assert_eq!(self.transcription.take(), Some(run));
            }
            DictationEffect::InsertText(run) => {
                prop_assert_eq!(self.runs.last(), Some(&run));
            }
        }
        Ok(())
    }

    fn run_reading(&mut self, effect: ReadingEffect) -> Result<(), TestCaseError> {
        match effect {
            ReadingEffect::StartReading(run) | ReadingEffect::StartReadingScreen(run) => {
                prop_assert_eq!(self.speech.replace(run), None);
                self.new_run(run)?;
            }
            ReadingEffect::StopReading(run) => prop_assert_eq!(self.speech.take(), Some(run)),
            ReadingEffect::PauseReading(run) | ReadingEffect::ResumeReading(run) => {
                prop_assert_eq!(self.speech, Some(run));
            }
        }
        Ok(())
    }

    fn new_run(&mut self, run: RunId) -> Result<(), TestCaseError> {
        prop_assert!(!self.runs.contains(&run), "{run:?} was used before");
        self.runs.push(run);
        Ok(())
    }

    /// What the session says it is doing is what is open.
    fn check(&self) -> Result<(), TestCaseError> {
        let (microphone, transcription, speech) = match self.driver.session.status() {
            Status::Idle | Status::Closed | Status::Inserting { .. } => (None, None, None),
            Status::Recording { run, .. } => (Some(run), None, None),
            Status::Transcribing { run, .. } => (None, Some(run), None),
            Status::ChoosingOnScreen(run)
            | Status::PreparingReading(run)
            | Status::Reading(run)
            | Status::ReadingPaused(run) => (None, None, Some(run)),
        };
        prop_assert_eq!(self.microphone, microphone);
        prop_assert_eq!(self.transcription, transcription);
        prop_assert_eq!(self.speech, speech);
        prop_assert!(
            self.driver.due().is_none_or(|due| due > self.now),
            "a due time in the past would make the caller spin"
        );
        Ok(())
    }
}

proptest! {
    // A failure found here becomes a named test, so there is no file of seeds.
    #![proptest_config(ProptestConfig {
        cases: 2000,
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    /// `World` checks the rules at every step: never recording and reading at once, no dictation
    /// effect while it is off, every start paired with its end, no run used twice.
    #[test]
    fn the_world_stays_consistent(
        dictation in prop::option::of(activation()),
        sequence in sequence(),
    ) {
        World::new(dictation).play(sequence)?;
    }

    #[test]
    fn cancel_always_comes_back_to_idle(
        dictation in prop::option::of(activation()),
        sequence in sequence(),
        source in prop_oneof![Just(Source::Key), Just(Source::External)],
        late in prop::collection::vec((result(), 0..4_usize), 0..10),
    ) {
        let mut world = World::new(dictation);
        world.play(sequence)?;
        let shortcut = Shortcut::Cancel;
        world.send(Event::Pressed { shortcut, source })?;
        let idle = if world.closed { Status::Closed } else { Status::Idle };
        prop_assert_eq!(world.driver.session.status(), idle);
        prop_assert_eq!(world.driver.due(), None);

        // And it stays there, whatever the cancelled work still has to say.
        world.play(late.into_iter().map(|(result, age)| (10, Input::Result(result, age))).collect())?;
        prop_assert_eq!(world.driver.session.status(), idle);
    }

    #[test]
    fn a_reading_never_comes_back_after_a_dictation(
        activation in activation(),
        sequence in prop::collection::vec((gap(), result().prop_map(|result| Input::Result(result, 0))), 0..30),
    ) {
        let mut world = World::new(Some(activation));
        let press = |shortcut| Event::Pressed { shortcut, source: Source::External };
        world.send(press(Shortcut::Read))?;
        world.send(press(Shortcut::Dictate))?;
        world.play(sequence)?;
        prop_assert_eq!(world.speech, None);
    }

    /// A key held under auto-repeat of any rhythm is one press, for any activation.
    #[test]
    fn auto_repeat_is_one_press(
        activation in activation(),
        gaps in prop::collection::vec((0..50_u64, 0..2000_u64, any::<bool>()), 0..40),
    ) {
        let mut d = Driver::new(activation);
        d.press(0, Shortcut::Dictate);
        let run = d.run();
        let mut now = 0;
        for (up, down, with_release) in gaps {
            now += down;
            if with_release {
                prop_assert_eq!(d.release(now, Shortcut::Dictate), []);
            }
            now += up;
            prop_assert_eq!(d.press(now, Shortcut::Dictate), []);
        }
        let is_same = matches!(d.session.status(), Status::Recording { run: now, .. } if now == run);
        prop_assert!(is_same, "the recording ended");
    }

    /// The tap or hold decision depends on the real edges only, however late the caller ticks.
    #[test]
    fn a_late_tick_does_not_change_the_decision(held in 0..1000_u64, late in 0..3000_u64) {
        let mut d = Driver::new(HOLD_OR_TOGGLE);
        d.press(0, Shortcut::Dictate);
        d.release(held, Shortcut::Dictate);
        d.tick(held + 50 + late);
        let is_tap = Duration::from_millis(held) < Duration::from_millis(300);
        let locked = matches!(d.session.status(), Status::Recording { locked: true, .. });
        prop_assert_eq!(locked, is_tap);
    }
}
