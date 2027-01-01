use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use audie_contract::{Activation, Activity, AppError, AppStatus, Trigger};
use audie_platform::{PlatformError, SendKey, Surroundings, TextInserter};
use audie_speech::{
    Cancel, Runs, SpeechError, SttOptions, Transcriber, TranscriberInfo, Transcript,
};
use audie_user_text::UserText;

use super::{Dictated, DictationOptions, DictationParts, DictationPipeline, Microphone, Recording};
use crate::{Coordinator, CoordinatorHandle, NotRewritten, ReadingDriver, Rewrite};

const PATIENCE: Duration = Duration::from_secs(5);

struct NoReading;
impl ReadingDriver for NoReading {
    fn run(&mut self, _: audie_session::ReadingEffect) {}
}

struct FakeMicrophone(Result<(), &'static str>);
impl Microphone for FakeMicrophone {
    fn open(&mut self) -> Result<(), AppError> {
        self.0.map_err(AppError::new)
    }
    fn close(&mut self) -> Result<Recording, AppError> {
        Ok(Recording(vec![0.1; 32_000]))
    }
    fn discard(&mut self) {}
}

type Answer = Box<dyn FnMut(&Cancel) -> Result<&'static str, SpeechError> + Send>;

struct FakeEngine(Answer);
impl Transcriber for FakeEngine {
    fn info(&self) -> TranscriberInfo {
        TranscriberInfo {
            languages: vec!["pt".to_owned()],
            detects_language: true,
            runs: Runs::OnDevice,
        }
    }
    fn transcribe(
        &mut self,
        _: &[f32],
        _: &SttOptions,
        cancel: &Cancel,
    ) -> Result<Transcript, SpeechError> {
        (self.0)(cancel).map(|text| Transcript {
            text: UserText::new(text),
            language: Some("pt".to_owned()),
        })
    }
}

struct FakeApp {
    typed: Sender<String>,
    sent: Arc<Mutex<Vec<Option<SendKey>>>>,
    before: Option<&'static str>,
    refuses: bool,
}
impl TextInserter for FakeApp {
    fn insert(&mut self, text: &UserText, then: Option<SendKey>) -> Result<(), PlatformError> {
        if self.refuses {
            return Err(PlatformError::Protected);
        }
        self.sent.lock().expect("no panic").push(then);
        self.typed
            .send(text.expose().to_owned())
            .expect("the test listens");
        Ok(())
    }
    fn surroundings(&mut self) -> Option<Surroundings> {
        self.before.map(|before| Surroundings {
            before: UserText::new(before),
            after: UserText::default(),
        })
    }
}

struct Setup {
    microphone: Result<(), &'static str>,
    tidy: Option<Rewrite>,
    before: Option<&'static str>,
    refuses: bool,
}
impl Default for Setup {
    fn default() -> Self {
        Self {
            microphone: Ok(()),
            tidy: None,
            before: None,
            refuses: false,
        }
    }
}

struct App {
    _coordinator: Coordinator,
    handle: CoordinatorHandle,
    statuses: Receiver<AppStatus>,
    typed: Receiver<String>,
    sent: Arc<Mutex<Vec<Option<SendKey>>>>,
    dictated: Arc<Mutex<Vec<(Dictated, Recording)>>>,
}

impl App {
    fn new(
        setup: Setup,
        answer: impl FnMut(&Cancel) -> Result<&'static str, SpeechError> + Send + 'static,
    ) -> Self {
        let (typed_by_app, typed) = channel();
        let (publish, statuses) = channel();
        let dictated = Arc::new(Mutex::new(Vec::new()));
        let journal = Arc::clone(&dictated);
        let sent = Arc::new(Mutex::new(Vec::new()));
        let keys = Arc::clone(&sent);
        let options = DictationOptions {
            tidy: setup.tidy,
            send: Some(SendKey::Enter),
            ..DictationOptions::default()
        };
        let coordinator = Coordinator::start(
            Box::new(move |status| drop(publish.send(status.clone()))),
            move |reporter| {
                let parts = DictationParts {
                    microphone: Box::new(FakeMicrophone(setup.microphone)),
                    transcriber: Box::new(FakeEngine(Box::new(answer))),
                    inserter: Box::new(FakeApp {
                        typed: typed_by_app,
                        sent: keys,
                        before: setup.before,
                        refuses: setup.refuses,
                    }),
                    options: Box::new(move || options.clone()),
                    on_dictated: Box::new(move |dictated, recording| {
                        let mut journal = journal.lock().expect("no panic");
                        journal.push((dictated, recording));
                    }),
                };
                let pipeline =
                    DictationPipeline::start(parts, reporter).expect("the threads start");
                Ok((pipeline, NoReading))
            },
        )
        .expect("the thread starts");
        let handle = coordinator.handle();
        handle.set_dictation(Some(Activation::Toggle));
        Self {
            _coordinator: coordinator,
            handle,
            statuses,
            typed,
            sent,
            dictated,
        }
    }

    fn wait(&self, what: impl Fn(&AppStatus) -> bool) -> AppStatus {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let status = self.statuses.recv_timeout(left).expect("it gets there");
            if what(&status) {
                return status;
            }
        }
    }

    fn dictate(&self) {
        self.handle.trigger(Trigger::Dictate);
        self.wait(|s| matches!(s.activity, Activity::Recording { ready: true, .. }));
        self.handle.trigger(Trigger::Dictate);
    }

    fn notice(&self) -> (String, Option<String>) {
        let status = self.wait(|s| s.notice.is_some());
        let notice = status.notice.expect("just checked");
        (notice.code, notice.error.map(|error| error.code))
    }
}

#[test]
fn what_was_said_is_tidied_fitted_and_typed() {
    let app = App::new(
        Setup {
            before: Some("Ele disse que"),
            ..Setup::default()
        },
        |_| Ok("Uhm, a casa  é é azul."),
    );
    app.dictate();
    assert_eq!(
        app.typed.recv_timeout(PATIENCE).expect("typed"),
        " a casa é é azul."
    );
    app.wait(|s| s.activity == Activity::Idle);
    let journal = app.dictated.lock().expect("no panic");
    let (dictated, recording) = &journal[0];
    assert_eq!(dictated.raw.expose(), "Uhm, a casa  é é azul.");
    assert_eq!(dictated.duration, Duration::from_secs(2));
    assert_eq!(recording.0.len(), 32_000);
}

#[test]
fn silence_types_nothing_and_says_so() {
    let app = App::new(Setup::default(), |_| Ok(" . "));
    app.dictate();
    assert_eq!(app.notice(), ("nothing_heard".to_owned(), None));
    assert!(app.typed.try_recv().is_err());
    assert!(app.dictated.lock().expect("no panic").is_empty());
}

#[test]
fn a_microphone_that_does_not_open_ends_the_dictation_with_its_cause() {
    let app = App::new(
        Setup {
            microphone: Err("no_microphone"),
            ..Setup::default()
        },
        |_| Ok("nunca"),
    );
    app.handle.trigger(Trigger::Dictate);
    assert_eq!(
        app.notice(),
        (
            "recording_failed".to_owned(),
            Some("no_microphone".to_owned())
        )
    );
}

#[test]
fn an_engine_that_panics_is_a_failure_and_the_next_dictation_works() {
    let mut calls = 0;
    let app = App::new(Setup::default(), move |_| {
        calls += 1;
        assert!(calls > 1, "the first one breaks");
        Ok("Agora foi.")
    });
    app.dictate();
    assert_eq!(
        app.notice(),
        (
            "transcription_failed".to_owned(),
            Some("engine_failed".to_owned())
        )
    );
    // The sound is the only copy of what the person said.
    let (kept, recording) = app.dictated.lock().expect("no panic")[0].clone();
    assert!(kept.text.is_blank() && !recording.0.is_empty());
    app.dictate();
    assert_eq!(
        app.typed.recv_timeout(PATIENCE).expect("typed"),
        "Agora foi."
    );
}

#[test]
fn escape_reaches_an_engine_at_work_and_nothing_is_typed() {
    let (started, starts) = channel();
    let (saw_cancel, cancelled) = channel();
    let app = App::new(Setup::default(), move |cancel| {
        started.send(()).expect("the test listens");
        while !cancel.is_cancelled() {
            std::thread::yield_now();
        }
        saw_cancel.send(()).expect("the test listens");
        Err(SpeechError::Cancelled)
    });
    app.dictate();
    starts
        .recv_timeout(PATIENCE)
        .expect("the engine is at work");
    app.handle.trigger(Trigger::Cancel);
    let status = app.wait(|s| s.activity == Activity::Idle);
    assert_eq!(status.notice, None);
    cancelled
        .recv_timeout(PATIENCE)
        .expect("the engine stopped");
    assert!(app.typed.try_recv().is_err());
}

#[test]
fn a_text_the_app_refuses_is_still_in_the_history() {
    let app = App::new(
        Setup {
            refuses: true,
            ..Setup::default()
        },
        |_| Ok("Texto longo."),
    );
    app.dictate();
    assert_eq!(
        app.notice(),
        (
            "insert_failed".to_owned(),
            Some("protected_field".to_owned())
        )
    );
    assert_eq!(app.dictated.lock().expect("no panic").len(), 1);
}

#[test]
fn the_tidy_text_is_what_is_typed_and_what_was_heard_is_kept() {
    let tidy: Rewrite = Arc::new(|passage, _| {
        assert_eq!(passage.text.expose(), "Marca na quarta.");
        Ok(UserText::new("Marca na quinta."))
    });
    let app = App::new(
        Setup {
            tidy: Some(tidy),
            ..Setup::default()
        },
        |_| Ok("Uhm, marca na quarta."),
    );
    app.dictate();
    let typed = app.typed.recv_timeout(PATIENCE).expect("typed");
    assert_eq!(typed, "Marca na quinta.");
    let status = app.wait(|s| s.activity == Activity::Idle);
    assert_eq!(status.notice, None);
    assert_eq!(*app.sent.lock().expect("no panic"), [Some(SendKey::Enter)]);
    let dictated = app.dictated.lock().expect("no panic");
    assert_eq!(dictated[0].0.raw.expose(), "Uhm, marca na quarta.");
    assert_eq!(dictated[0].0.text.expose(), "Marca na quinta.");
}

#[test]
fn a_text_that_was_not_tidied_is_typed_as_it_is_and_waits_for_the_person_to_send_it() {
    let tidy: Rewrite = Arc::new(|_, _| Err(NotRewritten::Any(AppError::new("offline"))));
    let app = App::new(
        Setup {
            tidy: Some(tidy),
            ..Setup::default()
        },
        |_| Ok("Bom dia."),
    );
    app.dictate();
    let typed = app.typed.recv_timeout(PATIENCE).expect("typed");
    assert_eq!(typed, "Bom dia.");
    let expected = ("typed_as_is".to_owned(), Some("offline".to_owned()));
    assert_eq!(app.notice(), expected);
    assert_eq!(*app.sent.lock().expect("no panic"), [None]);
}

#[test]
fn escape_while_the_text_is_tidied_types_nothing() {
    let (started, starts) = channel();
    let started = Mutex::new(started);
    let tidy: Rewrite = Arc::new(move |_, cancel| {
        started.lock().expect("no panic").send(()).ok();
        while !cancel.is_cancelled() {
            std::thread::yield_now();
        }
        Err(NotRewritten::Any(AppError::new("cancelled")))
    });
    let app = App::new(
        Setup {
            tidy: Some(tidy),
            ..Setup::default()
        },
        |_| Ok("Bom dia."),
    );
    app.dictate();
    starts.recv_timeout(PATIENCE).expect("it is being tidied");
    app.handle.trigger(Trigger::Cancel);
    let status = app.wait(|s| s.activity == Activity::Idle);
    assert_eq!(status.notice, None);
    // The engine is free again, and what it had is gone.
    app.dictate();
    starts.recv_timeout(PATIENCE).expect("the next one");
    assert!(app.typed.try_recv().is_err());
    assert!(app.dictated.lock().expect("no panic").is_empty());
}
