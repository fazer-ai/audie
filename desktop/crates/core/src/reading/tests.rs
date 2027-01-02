use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use audie_audio::{
    AudioError, Device, DeviceId, OpenOutput, OutputStream, Outputs, Player, Render,
};
use audie_contract::{Activity, AppError, AppStatus, Trigger};
use audie_platform::picture::Picture;
use audie_platform::{PlatformError, ScreenReader, Selection, SelectionReader};
use audie_session::RunId;
use audie_speech::{
    Cancel, Flow, Recent, Runs, SpeechError, Speed, Synthesizer, SynthesizerInfo, TtsRequest,
    TtsSink, WordMark, WordTiming,
};
use audie_text::language::Lang;
use audie_timeline::{ChunkTimeline, HistoryTimeline, ReadingProgress};
use audie_user_text::UserText;

use super::{
    Highlighter, ReadText, ReadingOptions, ReadingParts, ReadingPipeline, Spoken, TAPE_RATE, Tape,
};
use crate::{Coordinator, CoordinatorHandle, NoDictation, NotRewritten, Rewrite};

const PATIENCE: Duration = Duration::from_secs(10);
const RATE: u32 = 8_000;
/// Of each word of the fake voice, half of it silence.
const WORD: usize = 800;

/// A device that plays in real time and makes no noise.
struct FakeOutputs;
impl Outputs for FakeOutputs {
    fn list(&self) -> Result<Vec<Device>, AudioError> {
        Ok(Vec::new())
    }
    fn open(&self, _: Option<&DeviceId>) -> Result<Box<dyn OpenOutput>, AudioError> {
        Ok(Box::new(FakeOutput))
    }
}

/// As a computer with no speaker.
struct NoOutputs;
impl Outputs for NoOutputs {
    fn list(&self) -> Result<Vec<Device>, AudioError> {
        Ok(Vec::new())
    }
    fn open(&self, _: Option<&DeviceId>) -> Result<Box<dyn OpenOutput>, AudioError> {
        Err(AudioError::NoDevice)
    }
}

struct FakeOutput;
impl OpenOutput for FakeOutput {
    fn id(&self) -> Option<DeviceId> {
        None
    }

    fn rate(&self) -> u32 {
        RATE
    }
    fn start(
        self: Box<Self>,
        mut render: Render,
        _: Box<dyn Fn() + Send>,
    ) -> Result<Box<dyn OutputStream>, AudioError> {
        let (alive, closed) = channel::<()>();
        std::thread::spawn(move || {
            let start = Instant::now();
            let mut at = Duration::ZERO;
            while closed.try_recv() != Err(std::sync::mpsc::TryRecvError::Disconnected) {
                render.render(RATE as usize / 100, start + at, |_| {});
                at += Duration::from_millis(10);
                std::thread::sleep((start + at).saturating_duration_since(Instant::now()));
            }
        });
        Ok(Box::new(FakeStream(alive)))
    }
}

struct FakeStream(#[allow(dead_code, reason = "dropping it ends the thread")] Sender<()>);
impl OutputStream for FakeStream {}

struct FakeSelection(Result<&'static str, PlatformError>);
impl SelectionReader for FakeSelection {
    fn read(&mut self) -> Result<Selection, PlatformError> {
        self.0
            .clone()
            .map(|text| Selection::new(UserText::new(text), None))
    }
}

/// Has a text written on it, or a person who never makes up their mind.
struct FakeScreen(Option<&'static str>);
impl ScreenReader for FakeScreen {
    fn read(
        &mut self,
        is_cancelled: &dyn Fn() -> bool,
        on_chosen: &dyn Fn(),
    ) -> Result<Option<Selection>, PlatformError> {
        let Some(text) = self.0 else {
            while !is_cancelled() {
                std::thread::sleep(Duration::from_millis(1));
            }
            return Ok(None);
        };
        on_chosen();
        let mut selection = Selection::new(UserText::new(text), None);
        selection.picture = Some(Arc::new(Picture {
            width: 1,
            height: 1,
            pixels: vec![255; 4],
            words: Vec::new(),
        }));
        Ok(Some(selection))
    }
}

/// Says one [`WORD`] of sound for each word, and tells when.
struct FakeVoice {
    spoken: Sender<(String, String)>,
    fails: Option<SpeechError>,
}
impl Synthesizer for FakeVoice {
    fn info(&self) -> SynthesizerInfo {
        SynthesizerInfo {
            voices: Vec::new(),
            word_timing: WordTiming::WithAudio,
            runs: Runs::OnDevice,
        }
    }
    fn synthesize(
        &mut self,
        request: &TtsRequest,
        sink: &mut dyn TtsSink,
        cancel: &Cancel,
    ) -> Result<(), SpeechError> {
        if let Some(error) = &self.fails {
            return Err(error.clone());
        }
        let text = request.text.expose();
        drop(self.spoken.send((request.voice.clone(), text.to_owned())));
        let mut from = 0;
        for (at, word) in text.split_whitespace().enumerate() {
            if cancel.is_cancelled() {
                return Err(SpeechError::Cancelled);
            }
            let start = from + text[from..].find(word).expect("it is there");
            from = start + word.len();
            sink.word(WordMark {
                text: start..from,
                samples: (at * WORD) as u64..((at + 1) * WORD) as u64,
            });
            let sound = [vec![0.5; WORD / 2], vec![0.0; WORD / 2]].concat();
            if sink.audio(&sound, RATE) == Flow::Stop {
                return Err(SpeechError::Cancelled);
            }
        }
        Ok(())
    }
}

/// Gives the same text again without the voice, as the app does, and tells when all is made.
struct Remembers<S>(Recent, S, Sender<()>);
impl<S: Synthesizer> Synthesizer for Remembers<S> {
    fn info(&self) -> SynthesizerInfo {
        self.1.info()
    }
    fn synthesize(
        &mut self,
        request: &TtsRequest,
        sink: &mut dyn TtsSink,
        cancel: &Cancel,
    ) -> Result<(), SpeechError> {
        self.0.synthesize(&mut self.1, request, sink, cancel)?;
        self.2.send(()).expect("it is awaited");
        Ok(())
    }
}

/// Says some words and then works on the next one until the gate closes, however cancelled it is.
struct GatedVoice {
    words: usize,
    gate: Receiver<()>,
}
impl Synthesizer for GatedVoice {
    fn info(&self) -> SynthesizerInfo {
        SynthesizerInfo {
            voices: Vec::new(),
            word_timing: WordTiming::WithAudio,
            runs: Runs::OnDevice,
        }
    }
    fn synthesize(
        &mut self,
        request: &TtsRequest,
        sink: &mut dyn TtsSink,
        _: &Cancel,
    ) -> Result<(), SpeechError> {
        let text = request.text.expose();
        let mut from = 0;
        for (at, word) in text.split_whitespace().take(self.words).enumerate() {
            let start = from + text[from..].find(word).expect("it is there");
            from = start + word.len();
            sink.word(WordMark {
                text: start..from,
                samples: (at * WORD) as u64..((at + 1) * WORD) as u64,
            });
            let sound = [vec![0.5; WORD / 2], vec![0.0; WORD / 2]].concat();
            sink.audio(&sound, RATE);
        }
        assert!(self.gate.recv().is_err());
        Err(SpeechError::Cancelled)
    }
}

/// Fails where the other one stops.
struct BreakingVoice(GatedVoice);
impl Synthesizer for BreakingVoice {
    fn info(&self) -> SynthesizerInfo {
        self.0.info()
    }
    fn synthesize(
        &mut self,
        request: &TtsRequest,
        sink: &mut dyn TtsSink,
        cancel: &Cancel,
    ) -> Result<(), SpeechError> {
        drop(self.0.synthesize(request, sink, cancel));
        Err(SpeechError::ModelMissing)
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Seen {
    Begin(String),
    Word(String),
    Timed(ChunkTimeline),
    At(ReadingProgress),
    PausedBefore(bool),
    End,
}

#[derive(Clone, Default)]
struct FakeHighlighter {
    seen: Arc<Mutex<Vec<Seen>>>,
    display: String,
    picture: Arc<Mutex<Weak<Picture>>>,
}
impl FakeHighlighter {
    fn push(&self, seen: Seen) {
        self.seen.lock().expect("no panic").push(seen);
    }
}
impl Highlighter for FakeHighlighter {
    fn begin(&mut self, _: RunId, selection: &Selection, display: &UserText) {
        if let Some(picture) = &selection.picture {
            *self.picture.lock().expect("no panic") = Arc::downgrade(picture);
        }
        display.expose().clone_into(&mut self.display);
        self.push(Seen::Begin(self.display.clone()));
    }
    fn show(&mut self, spoken: &Spoken) {
        // The words of a rewrite are not in the text.
        let Some(word) = spoken.word.clone() else {
            return;
        };
        let units: Vec<u16> = self.display.encode_utf16().collect();
        let word = &units[word.start as usize..word.end as usize];
        let word = String::from_utf16(word).expect("whole characters");
        assert_ne!(word, "pânico", "it fails, as the test asked");
        self.push(Seen::Word(word));
    }
    fn chunk(&mut self, timeline: &ChunkTimeline) {
        self.push(Seen::Timed(timeline.clone()));
    }
    fn progress(&mut self, progress: &ReadingProgress) {
        self.push(Seen::At(progress.clone()));
    }
    fn paused_before_sound(&mut self, is_paused: bool) {
        self.push(Seen::PausedBefore(is_paused));
    }
    fn end(&mut self) {
        self.push(Seen::End);
    }
}

/// Hands over the sound and its timeline when the reading ends.
struct FakeTape(Vec<f32>, Sender<(Vec<f32>, HistoryTimeline)>);
impl Tape for FakeTape {
    fn push(&mut self, pcm: &[f32]) {
        self.0.extend_from_slice(pcm);
    }
    fn finish(self: Box<Self>, timeline: HistoryTimeline) {
        drop(self.1.send((self.0, timeline)));
    }
}

struct App {
    _coordinator: Coordinator,
    handle: CoordinatorHandle,
    statuses: Receiver<AppStatus>,
    spoken: Receiver<(String, String)>,
    seen: Arc<Mutex<Vec<Seen>>>,
    picture: Arc<Mutex<Weak<Picture>>>,
    read: Receiver<ReadText>,
    taped: Receiver<(Vec<f32>, HistoryTimeline)>,
    previewer: super::Previewer,
}

impl App {
    fn new(selection: Result<&'static str, PlatformError>, fails: Option<SpeechError>) -> Self {
        let voices = vec![
            (Lang::PtBr, "ana".to_owned()),
            (Lang::EnUs, "amy".to_owned()),
        ];
        Self::with_voices(selection, fails, voices)
    }

    fn rewriting(selection: &'static str, rewrite: Rewrite) -> Self {
        let voices = vec![(Lang::PtBr, "ana".to_owned())];
        Self::start(Ok(selection), voices, Some(rewrite), |spoken| {
            Box::new(FakeVoice {
                spoken,
                fails: None,
            })
        })
    }

    fn with_voice(
        selection: Result<&'static str, PlatformError>,
        voice: impl Synthesizer + 'static,
    ) -> Self {
        let voices = vec![(Lang::PtBr, "ana".to_owned())];
        Self::start(selection, voices, None, |_| Box::new(voice))
    }

    fn with_voices(
        selection: Result<&'static str, PlatformError>,
        fails: Option<SpeechError>,
        voices: Vec<(Lang, String)>,
    ) -> Self {
        Self::start(selection, voices, None, |spoken| {
            Box::new(FakeVoice { spoken, fails })
        })
    }

    fn start(
        selection: Result<&'static str, PlatformError>,
        voices: Vec<(Lang, String)>,
        rewrite: Option<Rewrite>,
        voice: impl FnOnce(Sender<(String, String)>) -> Box<dyn Synthesizer>,
    ) -> Self {
        Self::start_on(Arc::new(FakeOutputs), selection, voices, rewrite, voice)
    }

    fn start_on(
        outputs: Arc<dyn Outputs>,
        selection: Result<&'static str, PlatformError>,
        voices: Vec<(Lang, String)>,
        rewrite: Option<Rewrite>,
        voice: impl FnOnce(Sender<(String, String)>) -> Box<dyn Synthesizer>,
    ) -> Self {
        let (publish, statuses) = channel();
        let (said, spoken) = channel();
        let voice = voice(said);
        let (journal, read) = channel();
        let (keep, taped) = channel();
        let (hand_over, previewer) = channel();
        let highlighter = FakeHighlighter::default();
        let seen = Arc::clone(&highlighter.seen);
        let picture = Arc::clone(&highlighter.picture);
        let coordinator = Coordinator::start(
            Box::new(move |status| drop(publish.send(status.clone()))),
            move |reporter| {
                let parts = ReadingParts {
                    screen: Box::new(FakeScreen(selection.clone().ok())),
                    selection: Box::new(FakeSelection(selection)),
                    synthesizer: voice,
                    player: Player::new(outputs),
                    highlighter: Box::new(highlighter),
                    options: Box::new(move || ReadingOptions {
                        voices: voices.clone(),
                        speed: Speed::NORMAL,
                        normalize: true,
                        rewrite: rewrite.clone(),
                        ..ReadingOptions::default()
                    }),
                    on_read: Box::new(move |text| {
                        drop(journal.send(text));
                        Some(Box::new(FakeTape(Vec::new(), keep.clone())))
                    }),
                };
                let pipeline = ReadingPipeline::start(parts, reporter)?;
                hand_over.send(pipeline.previewer()).expect("it is awaited");
                Ok((NoDictation, pipeline))
            },
        )
        .expect("the thread starts");
        Self {
            handle: coordinator.handle(),
            _coordinator: coordinator,
            statuses,
            spoken,
            seen,
            picture,
            read,
            taped,
            previewer: previewer.recv().expect("it was sent"),
        }
    }

    fn wait(&self, what: impl Fn(&AppStatus) -> bool) -> AppStatus {
        let end = Instant::now() + PATIENCE;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            let status = self
                .statuses
                .recv_timeout(left)
                .expect("it happens in time");
            if what(&status) {
                return status;
            }
        }
    }

    fn wait_seen(&self, last: &Seen) -> Vec<Seen> {
        let end = Instant::now() + PATIENCE;
        loop {
            let seen = self.seen.lock().expect("no panic").clone();
            if seen.contains(last) {
                return seen;
            }
            assert!(Instant::now() < end, "{seen:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

fn words(seen: &[Seen]) -> Vec<&str> {
    seen.iter()
        .filter_map(|seen| match seen {
            Seen::Word(word) => Some(word.as_str()),
            _ => None,
        })
        .collect()
}

/// A busy machine may miss a word, but never shows one that is not there, or goes back.
fn assert_follows(seen: &[Seen], text: &[&str]) {
    let shown = words(seen);
    let mut rest = text.iter();
    let in_order = shown.iter().all(|word| rest.any(|other| other == word));
    assert!(in_order && shown.len() * 2 > text.len(), "{shown:?}");
}

fn is_idle(status: &AppStatus) -> bool {
    matches!(status.activity, Activity::Idle)
}

fn is_reading(status: &AppStatus) -> bool {
    matches!(status.activity, Activity::Reading { speaking: true, .. })
}

#[test]
fn a_selection_is_spoken_and_each_word_is_marked_in_the_text_the_person_sees() {
    let app = App::new(Ok("Pago **R$ 20** hoje."), None);
    app.handle.trigger(Trigger::Read);
    app.wait(is_reading);
    let status = app.wait(is_idle);
    assert_eq!(status.notice, None);
    let seen = app.wait_seen(&Seen::End);
    assert_eq!(
        seen.first(),
        Some(&Seen::Begin("Pago R$ 20 hoje.".to_owned()))
    );
    // "vinte reais" are two spoken words and one place in the text.
    assert_follows(&seen, &["Pago", "R$ 20", "hoje."]);
    let read = app.read.try_recv().expect("the history has it");
    assert_eq!(read.text.expose(), "Pago R$ 20 hoje.");
    assert_eq!(read.language, Lang::PtBr);
    assert_eq!(read.voice.as_deref(), Some("ana"));
}

#[test]
fn a_text_stopped_halfway_is_made_once_and_marked_again() {
    const TEXT: &str = "O time gostou muito da frase que ele viu na aula de hoje.";
    let (tell, made) = channel();
    let app = App::start(
        Ok(TEXT),
        vec![(Lang::PtBr, "ana".to_owned())],
        None,
        |spoken| {
            let voice = FakeVoice {
                spoken,
                fails: None,
            };
            Box::new(Remembers(Recent::default(), voice, tell))
        },
    );
    app.handle.trigger(Trigger::Read);
    app.wait(is_reading);
    made.recv_timeout(PATIENCE).expect("it is made at once");
    app.handle.trigger(Trigger::Read);
    app.wait(is_idle);
    app.wait_seen(&Seen::End);
    let heard = app.seen.lock().expect("no panic").clone();
    assert!(!words(&heard).contains(&"hoje."), "{heard:?}");
    app.seen.lock().expect("no panic").clear();

    app.handle.trigger(Trigger::Read);
    app.wait(is_reading);
    app.wait(is_idle);
    let text: Vec<_> = TEXT.split(' ').collect();
    assert_follows(&app.wait_seen(&Seen::End), &text);
    let asked: Vec<_> = app.spoken.try_iter().map(|(_, text)| text).collect();
    assert_eq!(asked, [TEXT]);
}

#[test]
fn a_part_of_the_screen_is_read_as_a_selection_is() {
    let app = App::new(Ok("São 20% hoje."), None);
    app.handle.trigger(Trigger::ReadScreen);
    app.wait(|status| status.activity == Activity::Choosing);
    app.wait(is_reading);
    assert_eq!(app.wait(is_idle).notice, None);
    assert_follows(&app.wait_seen(&Seen::End), &["São", "20%", "hoje."]);
    let read = app.read.try_recv().expect("the history has it");
    assert_eq!(read.text.expose(), "São 20% hoje.");
}

#[test]
fn giving_up_the_part_of_the_screen_says_nothing_and_leaves_the_app_ready() {
    let app = App::new(Err(PlatformError::NothingSelected), None);
    for _ in 0..2 {
        app.handle.trigger(Trigger::ReadScreen);
        app.wait(|status| status.activity == Activity::Choosing);
        app.handle.trigger(Trigger::Cancel);
        assert_eq!(app.wait(is_idle).notice, None);
    }
}

#[test]
fn a_picture_with_no_words_has_a_notice_of_its_own() {
    let app = App::new(Ok(" - "), None);
    app.handle.trigger(Trigger::ReadScreen);
    app.wait(|status| status.activity == Activity::Choosing);
    let notice = app.wait(is_idle).notice.expect("the person is told");
    assert_eq!(notice.error, Some(AppError::new("no_text_in_picture")));
}

#[test]
fn a_picture_is_let_go_when_the_highlight_has_what_it_wants_of_it() {
    let app = App::new(Ok("Uma frase bem comprida, com muitas palavras."), None);
    app.handle.trigger(Trigger::ReadScreen);
    let seen = app.wait_seen(&Seen::Word("Uma".to_owned()));
    assert!(!seen.contains(&Seen::End));
    assert!(app.picture.lock().expect("no panic").upgrade().is_none());
}

#[test]
fn a_highlight_that_panics_is_told_that_the_reading_is_over() {
    let app = App::new(Ok("Uma frase em pânico agora."), None);
    app.handle.trigger(Trigger::Read);
    app.wait(is_reading);
    app.wait(is_idle);
    app.wait_seen(&Seen::End);
}

#[test]
fn each_language_is_read_by_its_own_voice() {
    let app = App::new(
        Ok("O time gostou muito da frase. The quick brown fox jumps over the lazy dog."),
        None,
    );
    app.handle.trigger(Trigger::Read);
    app.wait(is_reading);
    app.wait(is_idle);
    let spoken: Vec<_> = app.spoken.try_iter().collect();
    let voices: Vec<_> = spoken.iter().map(|(voice, _)| voice.as_str()).collect();
    assert_eq!(voices, ["ana", "amy"], "{spoken:?}");
    let text = "O time gostou muito da frase. The quick brown fox jumps over the lazy dog.";
    let text: Vec<_> = text.split(' ').collect();
    assert_follows(&app.wait_seen(&Seen::End), &text);
}

#[test]
fn a_quote_in_another_language_goes_to_its_voice_and_back() {
    const TEXT: &str =
        "O time gostou muito da frase “the quick brown fox jumps over it” que ele viu na aula.";
    let app = App::new(Ok(TEXT), None);
    app.handle.trigger(Trigger::Read);
    app.wait(is_reading);
    app.wait(is_idle);
    let voices: Vec<_> = app.spoken.try_iter().map(|(voice, _)| voice).collect();
    assert_eq!(voices, ["ana", "amy", "ana"]);
    let text: Vec<_> = TEXT.split(' ').collect();
    assert_follows(&app.wait_seen(&Seen::End), &text);
}

#[test]
fn a_stop_is_heard_at_once_and_takes_the_mark_away() {
    let app = App::new(
        Ok("Uma frase bem comprida, com muitas palavras, que ninguém vai ouvir até o fim."),
        None,
    );
    app.handle.trigger(Trigger::Read);
    app.wait(is_reading);
    app.wait_seen(&Seen::Word("Uma".to_owned()));
    app.handle.trigger(Trigger::Read);
    app.wait(is_idle);
    let seen = app.wait_seen(&Seen::End);
    assert!(!seen.contains(&Seen::Word("fim.".to_owned())), "{seen:?}");
}

#[test]
fn a_pause_holds_the_word_and_the_reading_goes_on_from_it() {
    let app = App::new(Ok("Uma frase com seis palavras aqui."), None);
    app.handle.trigger(Trigger::Read);
    app.wait(is_reading);
    app.wait_seen(&Seen::Word("frase".to_owned()));
    app.handle.trigger(Trigger::Pause);
    app.wait(|status| matches!(status.activity, Activity::Reading { paused: true, .. }));
    std::thread::sleep(Duration::from_millis(100));
    let held = app.seen.lock().expect("no panic").len();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(app.seen.lock().expect("no panic").len(), held);
    app.handle.trigger(Trigger::Pause);
    app.wait(is_idle);
    let seen = app.wait_seen(&Seen::End);
    assert_follows(&seen, &["Uma", "frase", "com", "seis", "palavras", "aqui."]);
    let is_before = |seen: &Seen| matches!(seen, Seen::PausedBefore(_));
    assert!(!seen.iter().any(is_before), "{seen:?}");
}

#[test]
fn the_highlight_knows_of_a_pause_with_nothing_heard() {
    let voices = vec![(Lang::PtBr, "ana".to_owned())];
    let app = App::start_on(
        Arc::new(NoOutputs),
        Ok("Uma frase com seis palavras aqui."),
        voices,
        None,
        |spoken| {
            Box::new(FakeVoice {
                spoken,
                fails: None,
            })
        },
    );
    app.handle.trigger(Trigger::Read);
    let seen = app.wait_seen(&Seen::PausedBefore(true));
    assert_eq!(seen.len(), 2, "{seen:?}");
    app.wait(|status| matches!(status.activity, Activity::Reading { paused: true, .. }));
    app.handle.trigger(Trigger::Pause);
    app.wait_seen(&Seen::PausedBefore(false));
}

#[test]
fn what_goes_wrong_reaches_the_person() {
    let cases = [
        (
            App::new(Err(PlatformError::NotAllowed), None),
            "not_allowed",
        ),
        (App::new(Ok(" \n--- "), None), "nothing_selected"),
        (
            App::with_voices(Ok("Um texto."), None, Vec::new()),
            "model_missing",
        ),
        (
            App::new(
                Ok("Um texto."),
                Some(SpeechError::Failed {
                    detail: "broke".to_owned(),
                }),
            ),
            "engine_failed",
        ),
    ];
    for (app, code) in cases {
        app.handle.trigger(Trigger::Read);
        let status = app.wait(|status| status.notice.is_some());
        let notice = status.notice.clone().expect("just checked");
        assert_eq!(notice.code, "speech_failed");
        assert_eq!(notice.error.map(|error| error.code).as_deref(), Some(code));
        assert!(is_idle(&status));
    }
}

#[test]
fn a_voice_can_be_heard_without_a_reading_and_a_failure_comes_back() {
    let app = App::new(Ok("Um texto."), None);
    let heard = app.previewer.play("Olá, tudo bem?", Lang::PtBr, "bia");
    assert_eq!(heard, Ok(()));
    let spoken = app.spoken.try_recv().expect("it was spoken");
    assert_eq!(spoken, ("bia".to_owned(), "Olá, tudo bem?".to_owned()));
    assert!(is_idle(&app.handle.status()));
    assert!(app.read.try_recv().is_err(), "it is not history");
    app.previewer.play("audie", Lang::PtBr, "bia").unwrap();
    let spoken = app.spoken.try_recv().expect("it was spoken");
    assert_eq!(spoken.1, "áudi", "as in a reading");

    let app = App::new(Ok("Um texto."), Some(SpeechError::ModelMissing));
    // Many times: the player, on its thread, must never tell of an end before the failure is told.
    for _ in 0..300 {
        let heard = app.previewer.play("Olá", Lang::PtBr, "bia");
        assert_eq!(heard.expect_err("it fails").code, "model_missing");
    }
}

/// Twenty seconds of it, twice as long as anyone here waits.
fn long() -> String {
    "um dois três quatro cinco. ".repeat(40)
}

#[test]
fn what_is_said_to_be_heard_ends_by_itself() {
    let app = App::new(Ok("Um texto."), None);
    let start = Instant::now();
    assert_eq!(
        app.previewer.play("Um dois três", Lang::PtBr, "bia"),
        Ok(())
    );
    assert_eq!(app.previewer.wait(), Ok(()));
    // Three words of a tenth of a second.
    assert!(start.elapsed() >= Duration::from_millis(250));
    assert_eq!(app.previewer.wait(), Ok(()), "nothing sounds");
}

#[test]
fn what_is_said_to_be_heard_can_be_stopped_and_gives_way_to_what_comes_next() {
    let app = App::new(Ok("Um texto."), None);
    let others: [&dyn Fn(); 3] = [
        &|| app.previewer.stop(),
        &|| assert_eq!(app.previewer.play("Olá", Lang::PtBr, "bia"), Ok(())),
        &|| app.handle.trigger(Trigger::Read),
    ];
    for other in others {
        assert_eq!(app.previewer.play(&long(), Lang::PtBr, "bia"), Ok(()));
        let previewer = app.previewer.clone();
        let (tell, ended) = channel();
        let waiting = std::thread::spawn(move || tell.send(previewer.wait()));
        // It is waiting for the end of the long one.
        while app.previewer.heard.lock().expect("no panic").is_some() {
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(ended.try_recv().is_err(), "it still sounds");
        other();
        assert_eq!(ended.recv_timeout(PATIENCE), Ok(Ok(())));
        drop(waiting.join().expect("no panic"));
    }
}

#[test]
fn a_reading_does_not_wait_for_the_rest_of_what_is_said_to_be_heard() {
    let (gate, closed) = channel();
    let voice = GatedVoice {
        words: 5,
        gate: closed,
    };
    let app = App::with_voice(Ok("Um texto."), voice);
    assert_eq!(app.previewer.play(&long(), Lang::PtBr, "ana"), Ok(()));
    app.handle.trigger(Trigger::Read);
    // Stopped already, with the engine still at work.
    assert_eq!(app.previewer.wait(), Ok(()));
    drop(gate);
}

#[test]
fn one_that_fails_after_it_started_says_why() {
    let (gate, closed) = channel::<()>();
    let voice = BreakingVoice(GatedVoice {
        words: 5,
        gate: closed,
    });
    let app = App::with_voice(Ok("Um texto."), voice);
    assert_eq!(app.previewer.play(&long(), Lang::PtBr, "ana"), Ok(()));
    drop(gate);
    let ended = app.previewer.wait();
    assert_eq!(ended.expect_err("it fails").code, "model_missing");
}

/// The highlight works out the word from these two, so they have to agree with the word.
#[test]
fn the_times_and_the_position_count_from_the_start_of_the_reading() {
    // Long enough for more than one chunk.
    let text = "um dois três quatro cinco seis. sete oito nove dez onze doze. ".repeat(6);
    let app = App::new(Ok(text.leak()), None);
    app.handle.trigger(Trigger::Read);
    let seen = app.wait_seen(&Seen::End);
    let mut chunks: Vec<&ChunkTimeline> = Vec::new();
    let mut before = 0;
    for seen in &seen {
        match seen {
            Seen::Timed(timeline) => chunks.push(timeline),
            Seen::At(progress) => {
                assert!(progress.played >= before);
                before = progress.played;
                let chunk = chunks.last().expect("the times come first");
                assert!(progress.played >= chunk.start);
                assert!(chunk.end.is_none_or(|end| progress.played <= end));
            }
            _ => {}
        }
    }
    let last = chunks.last().expect("it has times");
    assert!(last.chunk > 0, "one chunk proves nothing");
}

#[test]
fn the_rewrite_is_what_is_spoken_and_the_text_the_person_sees_is_theirs() {
    let app = App::rewriting(
        "Reunião c/ o time.",
        Arc::new(|passage, _| {
            let text = passage.text.expose().replace("c/", "com");
            Ok(UserText::new(text))
        }),
    );
    app.handle.trigger(Trigger::Read);
    app.wait(is_reading);
    let status = app.wait(is_idle);
    assert_eq!(status.notice, None);
    let (_, spoken) = app.spoken.try_recv().expect("it was spoken");
    assert_eq!(spoken, "Reunião com o time.");
    let seen = app.wait_seen(&Seen::End);
    assert_eq!(words(&seen), Vec::<&str>::new());
    let begin = Seen::Begin("Reunião c/ o time.".to_owned());
    assert_eq!(seen.first(), Some(&begin));
}

#[test]
fn the_later_parts_of_a_table_go_with_the_names_of_its_columns_and_nothing_else_has_them() {
    let rows = (0..30).map(|i| format!("Vila Serena {i}\t3{i}\t12.4{i}"));
    let table = ["Cidade\tÁrea\tPopulação".to_owned()]
        .into_iter()
        .chain(rows);
    let table: &'static str = Box::leak(table.collect::<Vec<_>>().join("\n").into_boxed_str());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&asked);
    let app = App::rewriting(
        table,
        Arc::new(move |passage, _| {
            kept.lock().expect("no panic").push(passage.clone());
            Ok(UserText::new("Uma parte."))
        }),
    );
    app.handle.trigger(Trigger::Read);
    app.wait(is_reading);
    app.wait(is_idle);
    let asked = asked.lock().expect("no panic");
    assert!(asked.len() >= 3, "{}", asked.len());
    assert_eq!(asked[0].columns, None);
    for passage in &asked[1..] {
        let columns = passage.columns.as_ref().map(UserText::expose);
        assert_eq!(columns, Some("Cidade, Área, População"));
        assert!(!passage.text.expose().contains("Cidade"));
    }
    let seen = app.wait_seen(&Seen::End);
    let Some(Seen::Begin(display)) = seen.first() else {
        panic!("nothing was shown");
    };
    assert_eq!(display.matches("Cidade").count(), 1);
    let kept = app.read.try_recv().expect("it was kept");
    assert_eq!(kept.text.expose(), display);
}

#[test]
fn a_rewrite_that_fails_costs_one_notice_and_no_word() {
    let calls = Arc::new(Mutex::new(0));
    let counted = Arc::clone(&calls);
    let text: &'static str = Box::leak("Uma frase para ler agora. ".repeat(60).into_boxed_str());
    let app = App::rewriting(
        text,
        Arc::new(move |_, _| {
            *counted.lock().expect("no panic") += 1;
            Err(NotRewritten::Any(AppError::new("offline")))
        }),
    );
    app.handle.trigger(Trigger::Read);
    let status = app.wait(|status| status.notice.is_some());
    assert!(is_reading(&status), "{status:?}");
    let notice = status.notice.expect("just checked");
    assert_eq!(notice.code, "read_as_is");
    app.handle.trigger(Trigger::Cancel);
    app.wait(is_idle);
    assert_eq!(*calls.lock().expect("no panic"), 1);
}

/// Each word of the timeline with the moment it starts, in samples of the tape.
fn starts(timeline: &HistoryTimeline) -> Vec<(String, usize)> {
    let units: Vec<u16> = timeline.display_text.encode_utf16().collect();
    let of_chunk = |chunk: &ChunkTimeline| {
        let from = chunk.start;
        let word = |span: &audie_timeline::TimedSpan| {
            let word = &units[span.text_start as usize..span.text_end as usize];
            let word = String::from_utf16(word).expect("whole characters");
            (word, (from + span.start) as usize)
        };
        chunk.words.iter().map(word).collect::<Vec<_>>()
    };
    timeline.chunks.iter().flat_map(of_chunk).collect()
}

/// The fake voice is loud for the first half of each word, and quiet for the second.
fn assert_in_step(sound: &[f32], starts: &[(String, usize)]) {
    let word = WORD * TAPE_RATE as usize / RATE as usize;
    for (text, at) in starts {
        let Some(sound) = sound.get(*at..at + word) else {
            continue;
        };
        assert!(sound[word / 4] > 0.4, "{text} is not at {at}");
        assert!(sound[word * 3 / 4].abs() < 0.1, "{text} is not at {at}");
    }
}

#[test]
fn the_tape_has_the_whole_reading_in_step_with_its_words() {
    // Two voices and more than one chunk, at a rate that is not the one of the tape.
    let text = "O time gostou da frase “the quick brown fox jumps over it” que ele viu. ".repeat(5);
    let count = text.split_whitespace().count();
    let app = App::new(Ok(text.leak()), None);
    app.handle.trigger(Trigger::Read);
    // The sound is made ahead of the player, so the tape is over long before the reading.
    let (sound, timeline) = app.taped.recv_timeout(PATIENCE).expect("it is kept");
    let starts = starts(&timeline);
    assert_eq!(starts.len(), count, "{starts:?}");
    assert!(timeline.chunks.len() > 1, "one chunk proves nothing");
    assert_eq!(timeline.sample_rate, TAPE_RATE);
    let end = timeline.chunks.last().and_then(|chunk| chunk.end);
    assert_eq!(end, Some(sound.len() as u64));
    assert_in_step(&sound, &starts);
}

#[test]
fn a_reading_that_is_stopped_or_fails_keeps_what_was_made() {
    let (go_on, gate) = channel();
    let app = App::with_voice(
        Ok("Uma frase com seis palavras aqui."),
        GatedVoice { words: 5, gate },
    );
    app.handle.trigger(Trigger::Read);
    app.wait(is_reading);
    app.handle.trigger(Trigger::Read);
    app.wait(is_idle);
    drop(go_on);
    let (sound, mut timeline) = app.taped.recv_timeout(PATIENCE).expect("it is kept");
    assert_eq!(sound.len(), 5 * WORD * TAPE_RATE as usize / RATE as usize);
    timeline.cut(sound.len() as u64);
    let starts = starts(&timeline);
    let words: Vec<_> = starts.iter().map(|(word, _)| word.as_str()).collect();
    assert_eq!(words, ["Uma", "frase", "com", "seis", "palavras"]);
    assert_in_step(&sound, &starts);
}
