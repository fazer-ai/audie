//! Drives a session on a synthetic clock, in milliseconds from the start of the test.

use std::time::{Duration, Instant};

use audie_session::{
    Activation, DictationEffect, Effect, Event, ReadingEffect, RunId, Session, Shortcut, Source,
    Status,
};

pub const HOLD_OR_TOGGLE: Activation = Activation::HoldOrToggle {
    threshold: Duration::from_millis(300),
};

pub struct Driver {
    pub session: Session,
    start: Instant,
}

impl Driver {
    pub fn new(activation: Activation) -> Self {
        Self::with(Some(activation))
    }

    pub fn dictation_off() -> Self {
        Self::with(None)
    }

    fn with(dictation: Option<Activation>) -> Self {
        Self {
            session: Session::new(dictation),
            start: Instant::now(),
        }
    }

    pub fn send(&mut self, ms: u64, event: Event) -> Vec<Effect> {
        let at = self.start + Duration::from_millis(ms);
        self.session.handle(event, at)
    }

    pub fn press(&mut self, ms: u64, shortcut: Shortcut) -> Vec<Effect> {
        let source = Source::Key;
        self.send(ms, Event::Pressed { shortcut, source })
    }

    pub fn release(&mut self, ms: u64, shortcut: Shortcut) -> Vec<Effect> {
        self.send(ms, Event::Released(shortcut))
    }

    pub fn external(&mut self, ms: u64, shortcut: Shortcut) -> Vec<Effect> {
        let source = Source::External;
        self.send(ms, Event::Pressed { shortcut, source })
    }

    pub fn tick(&mut self, ms: u64) -> Vec<Effect> {
        self.send(ms, Event::Tick)
    }

    pub fn due(&self) -> Option<u64> {
        let due = self.session.due()?.duration_since(self.start);
        u64::try_from(due.as_millis()).ok()
    }

    /// The run of what is going on.
    #[track_caller]
    pub fn run(&self) -> RunId {
        match self.session.status() {
            Status::Recording { run, .. }
            | Status::Transcribing { run, .. }
            | Status::Inserting { run, .. }
            | Status::ChoosingOnScreen(run)
            | Status::PreparingReading(run)
            | Status::Reading(run)
            | Status::ReadingPaused(run) => run,
            Status::Idle | Status::Closed => unreachable!("nothing is running"),
        }
    }

    #[track_caller]
    pub fn assert_recording(&self, expect_locked: bool) {
        assert!(
            matches!(self.session.status(), Status::Recording { locked, .. } if locked == expect_locked),
            "expected a recording with locked = {expect_locked}, got {:?}",
            self.session.status()
        );
    }

    #[track_caller]
    pub fn assert_transcribing(&self, expect_queued: bool) {
        assert!(
            matches!(self.session.status(), Status::Transcribing { queued, .. } if queued == expect_queued),
            "expected a transcription with queued = {expect_queued}, got {:?}",
            self.session.status()
        );
    }

    /// Records from 0 to 100 ms with external presses, and leaves the session transcribing.
    #[track_caller]
    pub fn start_transcribing(&mut self) -> RunId {
        self.external(0, Shortcut::Dictate);
        let run = self.run();
        assert_eq!(self.external(100, Shortcut::Dictate), finish(run));
        run
    }

    /// Ends the transcription and the insertion in course, at `ms`. Returns the last effects.
    #[track_caller]
    pub fn drain(&mut self, ms: u64) -> Vec<Effect> {
        let run = self.run();
        assert_eq!(
            self.send(ms, Event::TranscriptReady(run)),
            [DictationEffect::InsertText(run).into()]
        );
        self.send(ms, Event::TextInserted(run))
    }

    /// Asks for a reading at `ms` and gets its first sound out.
    #[track_caller]
    pub fn start_reading(&mut self, ms: u64) -> RunId {
        let effects = self.external(ms, Shortcut::Read);
        let run = self.run();
        assert_eq!(effects, [ReadingEffect::StartReading(run).into()]);
        assert_eq!(self.send(ms, Event::SpeechStarted(run)), []);
        assert_eq!(self.session.status(), Status::Reading(run));
        run
    }
}

/// What ends a recording that will be transcribed.
pub fn finish(run: RunId) -> [Effect; 2] {
    [
        DictationEffect::StopRecording(run).into(),
        DictationEffect::Transcribe(run).into(),
    ]
}

pub fn start(run: RunId) -> [Effect; 1] {
    [DictationEffect::StartRecording(run).into()]
}
