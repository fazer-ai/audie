//! The real voice, the real dictation and a real AI, from the pipelines of the app to its history.
//! Nothing is heard and nothing is typed. By hand, since CI has neither the models nor a key:
//!
//! ```sh
//! AUDIE_APP=<program of a built app> AUDIE_ESPEAK=<folder with espeak-ng> AUDIE_MODELS=<folder> \
//! AUDIE_ADDRESS=https://api.openai.com/v1 AUDIE_MODEL=<model> AUDIE_KEY=<key> \
//!     cargo test -p audie-app --lib real:: -- --ignored --nocapture --test-threads 1
//! ```
//!
//! `a_file_becomes_text` also wants `AUDIE_FILES`: files of any size, one path in each line.
//!
//! `AUDIE_MODELS` has `canora-portuguese` and `parakeet-ultra`. The key goes through the keychain of
//! the system, under a name of its own, and is taken away in the end.

#![allow(clippy::print_stdout, reason = "a person reads what it says")]

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use audie_audio::{
    AudioError, Device as Output, DeviceId, OpenOutput, OutputStream, Outputs, Player, Render,
};
use audie_contract::{
    Activation, Activity, AppError, AppStatus, HistoryQuery, HistoryTrack, Settings, Trigger,
};
use audie_core::{
    Coordinator, DictationOptions, DictationParts, DictationPipeline, Highlighter, Microphone,
    NoDictation, ReadingDriver, ReadingOptions, ReadingParts, ReadingPipeline, Recording, Spoken,
};
use audie_history::History;
use audie_platform::{
    PlatformError, Selection, SelectionReader, SendKey, Surroundings, TextInserter,
};
use audie_speech::{Cancel, Speed, SttOptions, TRANSCRIPTION_RATE, Transcriber as _};
use audie_text::language::Lang;
use audie_timeline::{ChunkTimeline, ReadingProgress};
use audie_user_text::UserText;
use audie_worker::process::Program;
use audie_worker::{Device, Load, Patience, RemoteSynthesizer, RemoteTranscriber, WorkerSetup};
use serde_json::{Value, json};

use crate::assistance::Assistance;
use crate::history::{heard, keep_dictation, keep_reading, list, sound, text, track};
use crate::keys::Keys;
use crate::replay::Replay;

const PATIENCE: Duration = Duration::from_secs(60);
const RATE: u32 = 24_000;
const READ: &str = "A reunião com o cliente ficou marcada para sexta-feira às dez horas da manhã. Antes disso, precisamos revisar o contrato, conferir os valores do orçamento e mandar a proposta por e-mail.";
const SAID: &str = "O orçamento ficou em vinte mil, não, desculpa, vinte e dois mil reais, e precisa ser aprovado até segunda-feira.";

fn variable(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set"))
}

fn worker(argument: &str, patience: Patience) -> WorkerSetup {
    let program = Program {
        path: variable("AUDIE_APP").into(),
        args: vec![argument.into()],
        build: env!("CARGO_PKG_VERSION").to_owned(),
    };
    WorkerSetup::new(program, patience)
}

fn load(config: Value) -> Load<Value> {
    Load {
        config,
        device: Device::Auto,
    }
}

fn voice() -> RemoteSynthesizer {
    let espeak = PathBuf::from(variable("AUDIE_ESPEAK"));
    let config = json!({
        "kind": "Canora",
        "folder": PathBuf::from(variable("AUDIE_MODELS")).join("canora-portuguese"),
        "espeak": { "program": espeak.join("espeak-ng"), "data": espeak.join("espeak-ng-data") },
    });
    let setup = worker("--speech-worker=tts", Patience::SYNTHESIS);
    RemoteSynthesizer::load(setup, &load(config), &Cancel::new()).unwrap()
}

/// How long from the shortcut to the first sound: with the voice still to be loaded, and then ready.
#[test]
#[ignore = "needs a built app and the models"]
fn the_first_sound_comes_soon() {
    let espeak = PathBuf::from(variable("AUDIE_ESPEAK"));
    for (kind, folder, voice) in [
        ("Canora", "canora-portuguese", "pf_beatriz"),
        ("Kokoro", "kokoro", "pf_dora"),
    ] {
        let config = json!({
            "kind": kind,
            "folder": PathBuf::from(variable("AUDIE_MODELS")).join(folder),
            "espeak": { "program": espeak.join("espeak-ng"), "data": espeak.join("espeak-ng-data") },
        });
        let setup = worker("--speech-worker=tts", Patience::SYNTHESIS);
        let start = Instant::now();
        let mut engine = RemoteSynthesizer::load(setup, &load(config), &Cancel::new()).unwrap();
        println!("{kind}: loaded in {} ms", start.elapsed().as_millis());
        for text in [
            "A reunião com o cliente",
            "A reunião com o cliente ficou marcada",
            "A reunião com o cliente ficou marcada para sexta-feira às dez",
            "A reunião com o cliente ficou marcada para sexta-feira às dez horas da manhã.",
        ] {
            let request = audie_speech::TtsRequest {
                text: UserText::new(text),
                voice: voice.to_owned(),
                language: None,
                speed: Speed::NORMAL,
            };
            let mut taken: Vec<_> = (0..5)
                .map(|_| {
                    use audie_speech::Synthesizer as _;
                    let start = Instant::now();
                    let mut pcm = Vec::new();
                    let mut sink = Sound(&mut pcm);
                    engine
                        .synthesize(&request, &mut sink, &Cancel::new())
                        .unwrap();
                    start.elapsed().as_millis()
                })
                .collect();
            taken.sort_unstable();
            println!(
                "{kind}: {} characters in {taken:?} ms",
                text.chars().count()
            );
        }
        let (publish, statuses) = channel::<AppStatus>();
        let options = ReadingOptions {
            voices: vec![(Lang::PtBr, voice.to_owned())],
            ..options()
        };
        let start = move |reporter| {
            let parts = ReadingParts {
                selection: Box::new(Selected),
                screen: Box::new(audie_platform::NoScreenReader),
                synthesizer: Box::new(engine),
                player: Player::new(Arc::new(Kept::default())),
                highlighter: Box::new(NoHighlight),
                options: Box::new(move || options.clone()),
                on_read: Box::new(|_| None),
            };
            Ok((NoDictation, ReadingPipeline::start(parts, reporter)?))
        };
        let publish = Box::new(move |status: &AppStatus| drop(publish.send(status.clone())));
        let app = Coordinator::start(publish, start).unwrap();
        for _ in 0..4 {
            let start = Instant::now();
            app.handle().trigger(Trigger::Read);
            wait(&statuses, |s| {
                matches!(s.activity, Activity::Reading { speaking: true, .. })
            });
            println!("{kind}: first sound in {} ms", start.elapsed().as_millis());
            app.handle().trigger(Trigger::Read);
            wait(&statuses, |s| s.activity == Activity::Idle);
        }
    }
}

fn ear() -> RemoteTranscriber {
    let models = PathBuf::from(variable("AUDIE_MODELS"));
    let config = json!({ "file": models.join("parakeet-ultra/parakeet-ultra-Q8_0.gguf") });
    let setup = worker("--speech-worker=stt", Patience::TRANSCRIPTION);
    RemoteTranscriber::load(setup, &load(config), &Cancel::new()).unwrap()
}

fn hear(ear: &mut RemoteTranscriber, pcm: &[f32], rate: u32) -> String {
    let options = SttOptions {
        language: Some("pt".to_owned()),
    };
    // A word cut at its first sound is lost on the engine without some quiet before it.
    let mut quiet = vec![0.0; TRANSCRIPTION_RATE as usize / 2];
    quiet.extend(resample(pcm, rate));
    let heard = ear.transcribe(&quiet, &options, &Cancel::new()).unwrap();
    heard.text.expose().to_owned()
}

/// Good enough for speech: a line between two samples.
fn resample(pcm: &[f32], rate: u32) -> Vec<f32> {
    let step = f64::from(rate) / f64::from(TRANSCRIPTION_RATE);
    let length = (pcm.len() as f64 / step) as usize;
    (0..length)
        .filter_map(|index| {
            let at = index as f64 * step;
            let (a, b) = (pcm.get(at as usize)?, pcm.get(at as usize + 1)?);
            Some(a + (b - a) * at.fract() as f32)
        })
        .collect()
}

/// A device that plays in real time, makes no noise and keeps what it was given.
#[derive(Clone, Default)]
struct Kept(Arc<Mutex<Vec<f32>>>);

impl Outputs for Kept {
    fn list(&self) -> Result<Vec<Output>, AudioError> {
        Ok(Vec::new())
    }
    fn open(&self, _: Option<&DeviceId>) -> Result<Box<dyn OpenOutput>, AudioError> {
        Ok(Box::new(self.clone()))
    }
}

impl OpenOutput for Kept {
    fn id(&self) -> Option<audie_audio::DeviceId> {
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
            while closed.try_recv() == Err(std::sync::mpsc::TryRecvError::Empty) {
                let mut kept = self.0.lock().unwrap();
                render.render(RATE as usize / 100, start + at, |sample| kept.push(sample));
                drop(kept);
                at += Duration::from_millis(10);
                std::thread::sleep((start + at).saturating_duration_since(Instant::now()));
            }
        });
        Ok(Box::new(Open(alive)))
    }
}

struct Open(#[allow(dead_code, reason = "dropping it ends the thread")] Sender<()>);
impl OutputStream for Open {}

struct Selected;
impl SelectionReader for Selected {
    fn read(&mut self) -> Result<Selection, PlatformError> {
        Ok(Selection {
            text: UserText::new(READ),
            process: None,
        })
    }
}

struct NoHighlight;
impl Highlighter for NoHighlight {
    fn begin(&mut self, _: audie_session::RunId, _: &Selection, _: &UserText) {}
    fn chunk(&mut self, _: &ChunkTimeline) {}
    fn progress(&mut self, _: &ReadingProgress) {}
    fn show(&mut self, _: &Spoken) {}
    fn end(&mut self) {}
}

struct NoReading;
impl ReadingDriver for NoReading {
    fn run(&mut self, _: audie_session::ReadingEffect) {}
}

struct Said(Vec<f32>);
impl Microphone for Said {
    fn open(&mut self) -> Result<(), AppError> {
        Ok(())
    }
    fn close(&mut self) -> Result<Recording, AppError> {
        Ok(Recording(self.0.clone()))
    }
    fn discard(&mut self) {}
}

struct Typed(Sender<String>);
impl TextInserter for Typed {
    fn insert(&mut self, text: &UserText, _: Option<SendKey>) -> Result<(), PlatformError> {
        self.0.send(text.expose().to_owned()).unwrap();
        Ok(())
    }
    fn surroundings(&mut self) -> Option<Surroundings> {
        None
    }
}

fn wait(statuses: &Receiver<AppStatus>, what: impl Fn(&AppStatus) -> bool) -> AppStatus {
    loop {
        let status = statuses.recv_timeout(PATIENCE).expect("it gets there");
        if what(&status) {
            return status;
        }
    }
}

/// Reads `READ` as the app does. The entry has its sound when it comes back.
fn read(history: &Arc<History>, options: ReadingOptions) -> (String, HistoryTrack) {
    let (publish, statuses) = channel::<AppStatus>();
    let (tell, told) = channel();
    let journal = Arc::clone(history);
    let start = move |reporter| {
        let parts = ReadingParts {
            selection: Box::new(Selected),
            screen: Box::new(audie_platform::NoScreenReader),
            synthesizer: Box::new(voice()),
            player: Player::new(Arc::new(Kept::default())),
            highlighter: Box::new(NoHighlight),
            options: Box::new(move || options.clone()),
            on_read: Box::new(move |read| {
                let tell = tell.clone();
                let changed = move || tell.send(()).unwrap_or_default();
                keep_reading(&journal, &Settings::default(), read, changed)
            }),
        };
        Ok((NoDictation, ReadingPipeline::start(parts, reporter)?))
    };
    let publish = Box::new(move |status: &AppStatus| drop(publish.send(status.clone())));
    let app = Coordinator::start(publish, start).unwrap();
    app.handle().trigger(Trigger::Read);
    // The entry, and then its sound.
    told.recv_timeout(PATIENCE).unwrap();
    told.recv_timeout(PATIENCE).unwrap();
    let last = std::iter::from_fn(|| statuses.try_recv().ok()).last();
    assert_eq!(last.and_then(|status| status.notice), None);
    let entries = list(history, HistoryQuery::default()).unwrap().entries;
    let id = entries[0].id.clone();
    let track = track(history, &id).unwrap();
    (id, track)
}

fn options() -> ReadingOptions {
    ReadingOptions {
        voices: vec![(Lang::PtBr, "pf_beatriz".to_owned())],
        speed: Speed::NORMAL,
        normalize: true,
        ..ReadingOptions::default()
    }
}

fn open() -> (tempfile::TempDir, Arc<History>) {
    let folder = tempfile::tempdir().unwrap();
    let history = Arc::new(History::open(folder.path()).unwrap());
    (folder, history)
}

fn bare(word: &str) -> String {
    let word = word.to_lowercase();
    word.trim_matches(|c: char| !c.is_alphanumeric()).to_owned()
}

/// Plays the history from a word, and writes down what came out of the speaker.
#[test]
#[ignore = "needs a built app and the models"]
fn the_history_plays_from_the_word_that_was_clicked() {
    let (_folder, history) = open();
    let (id, track) = read(&history, options());
    let units: Vec<u16> = track.text.encode_utf16().collect();
    let word = |at: usize| {
        let word = &track.words[at];
        String::from_utf16(&units[word.start as usize..word.end as usize]).unwrap()
    };
    println!("{} words in {} ms", track.words.len(), track.duration);
    let mut ear = ear();
    let speaker = Kept::default();
    let replay = Replay::new(Player::new(Arc::new(speaker.clone())), || {});
    let mut wrong = 0;
    for at in (0..track.words.len() - 3).step_by(3) {
        speaker.0.lock().unwrap().clear();
        let sound = sound(&history, &id).unwrap();
        replay
            .play(id.clone(), sound, track.words[at].at, None)
            .unwrap();
        std::thread::sleep(Duration::from_millis(2_500));
        replay.stop();
        let pcm = std::mem::take(&mut *speaker.0.lock().unwrap());
        let heard = hear(&mut ear, &pcm, RATE);
        let expected: Vec<_> = (at..at + 3).map(|at| bare(&word(at))).collect();
        let first: Vec<_> = heard.split_whitespace().take(3).map(bare).collect();
        let is_right = first.first() == expected.first();
        wrong += usize::from(!is_right);
        println!(
            "{} from {expected:?}: {heard}",
            if is_right { "ok " } else { "???" }
        );
    }
    println!("{wrong} started somewhere else");
}

fn with_ai(test: impl FnOnce(&Arc<Assistance>, &Settings)) {
    let mut settings = Settings::default();
    settings.assistant.address = variable("AUDIE_ADDRESS");
    settings.assistant.model = variable("AUDIE_MODEL");
    settings.assistant.wait = 60;
    settings.reading.rewrite.enabled = true;
    let service = format!("ai.fazer.audie.test-{}", std::process::id());
    let key = std::env::var("AUDIE_KEY").unwrap_or_default();
    Assistance::new(Keys::new(service.clone()))
        .set_key(&settings.assistant, &key)
        .unwrap();
    // Another one, as after opening the app again: the key can only come from the keychain.
    let assistance = Arc::new(Assistance::new(Keys::new(service)));
    let found = assistance.key(&settings.assistant);
    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        test(&assistance, &settings);
    }));
    assistance.set_key(&settings.assistant, "").unwrap();
    println!("the key was {found:?} in the keychain");
    done.unwrap();
}

#[test]
#[ignore = "needs a built app, the models and an AI service"]
fn a_reading_goes_through_the_ai() {
    with_ai(|assistance, settings| {
        println!(
            "{} models",
            assistance.models(&settings.assistant).unwrap().len()
        );
        let (_folder, history) = open();
        let options = ReadingOptions {
            rewrite: assistance.for_reading(settings),
            ..options()
        };
        let (id, track) = read(&history, options);
        let mut file = sound(&history, &id).unwrap();
        let (mut pcm, mut part) = (Vec::new(), Vec::new());
        while file.read(&mut part).unwrap() {
            pcm.extend_from_slice(&part);
        }
        println!(
            "{} marks\nheard: {}",
            track.words.len(),
            hear(&mut ear(), &pcm, RATE)
        );
    });
}

#[test]
#[ignore = "needs a built app, the models and an AI service"]
fn a_dictation_goes_through_the_ai() {
    with_ai(|assistance, settings| {
        let (_folder, history) = open();
        let mut pcm = Vec::new();
        let mut voice = voice();
        speak(&mut voice, &mut pcm);
        let tidy = assistance.for_dictation(settings, true);
        let (publish, statuses) = channel::<AppStatus>();
        let (type_in, typed) = channel();
        let (tell, told) = channel();
        let journal = Arc::clone(&history);
        let start = move |reporter| {
            let parts = DictationParts {
                microphone: Box::new(Said(resample(&pcm, RATE))),
                transcriber: Box::new(ear()),
                inserter: Box::new(Typed(type_in)),
                options: Box::new(move || DictationOptions {
                    language: Some("pt".to_owned()),
                    tidy: tidy.clone(),
                    ..DictationOptions::default()
                }),
                on_dictated: Box::new(move |dictated, recording| {
                    let tell = tell.clone();
                    let changed = move || tell.send(()).unwrap_or_default();
                    keep_dictation(&journal, &Settings::default(), dictated, recording, changed);
                }),
            };
            Ok((DictationPipeline::start(parts, reporter)?, NoReading))
        };
        let publish = Box::new(move |status: &AppStatus| drop(publish.send(status.clone())));
        let app = Coordinator::start(publish, start).unwrap();
        app.handle().set_dictation(Some(Activation::Toggle));
        app.handle().trigger(Trigger::Dictate);
        wait(&statuses, |s| {
            matches!(s.activity, Activity::Recording { ready: true, .. })
        });
        app.handle().trigger(Trigger::Dictate);
        let typed = typed.recv_timeout(PATIENCE).unwrap();
        told.recv_timeout(PATIENCE).unwrap();
        told.recv_timeout(PATIENCE).unwrap();
        let status = wait(&statuses, |s| s.activity == Activity::Idle);
        assert_eq!(status.notice, None);
        let id = list(&history, HistoryQuery::default()).unwrap().entries[0]
            .id
            .clone();
        println!("heard: {}", heard(&history, &id).unwrap().unwrap());
        println!("kept:  {}", text(&history, &id).unwrap().unwrap());
        println!("typed: {typed}");
    });
}

struct Sound<'a>(&'a mut Vec<f32>);
impl audie_speech::TtsSink for Sound<'_> {
    fn audio(&mut self, pcm: &[f32], rate: u32) -> audie_speech::Flow {
        assert_eq!(rate, RATE);
        self.0.extend_from_slice(pcm);
        audie_speech::Flow::Continue
    }
    fn word(&mut self, _: audie_speech::WordMark) {}
}

fn speak(voice: &mut RemoteSynthesizer, pcm: &mut Vec<f32>) {
    use audie_speech::Synthesizer as _;
    let request = audie_speech::TtsRequest {
        text: UserText::new(SAID),
        voice: "pf_beatriz".to_owned(),
        language: None,
        speed: Speed::NORMAL,
    };
    voice
        .synthesize(&request, &mut Sound(pcm), &Cancel::new())
        .unwrap();
}

struct InMemory(Sender<audie_core::Dictated>);
impl audie_core::FileDraft for InMemory {
    fn push(&mut self, _: &[f32]) {}
    fn keep(self: Box<Self>, _: String, dictated: audie_core::Dictated) -> Result<(), AppError> {
        self.0.send(dictated).unwrap();
        Ok(())
    }
}

/// How long a file takes, how its progress moves, and what is understood of it.
#[test]
#[ignore = "needs a built app, the models and files"]
fn a_file_becomes_text() {
    let paths = variable("AUDIE_FILES");
    let (keep, kept) = channel();
    let files = audie_core::Files::start(audie_core::FileParts {
        transcriber: Box::new(ear()),
        options: Box::new(|| DictationOptions {
            language: Some("pt".to_owned()),
            ..DictationOptions::default()
        }),
        draft: Box::new(move || Box::new(InMemory(keep.clone()))),
        on_failed: Box::new(|error| println!("failed: {error}")),
        on_changed: Box::new(|| {}),
    })
    .unwrap();
    for path in paths.lines().map(PathBuf::from) {
        let start = Instant::now();
        files.add(vec![path.clone()]);
        let mut shown = Vec::new();
        loop {
            match files.list().last().map(|job| job.state.clone()) {
                Some(audie_contract::FileState::Working { percent }) => {
                    if shown.last() != Some(&percent) {
                        shown.push(percent);
                    }
                }
                Some(audie_contract::FileState::Waiting) => {}
                _ => break,
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        println!(
            "{} in {:.1} s, {} steps",
            path.display(),
            start.elapsed().as_secs_f32(),
            shown.len()
        );
        if let Ok(dictated) = kept.try_recv() {
            println!(
                "{:.1} s of sound: {}",
                dictated.duration.as_secs_f32(),
                dictated.text.expose()
            );
        }
    }
}
