//! Both halves with real processes: `audie-worker-fake` is the child, and it fails in every way.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "the setting that allows them in tests does not see the helpers of this file"
)]

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};
use std::{fs, thread};

use audie_speech::{
    Cancel, Flow, SpeechError, Speed, SttOptions, Synthesizer, Transcriber, TtsRequest, TtsSink,
    WordMark,
};
use audie_user_text::UserText;
use audie_worker::process::{Limits, Program};
use audie_worker::{
    Allowance, Device, Load, Patience, RemoteSynthesizer, RemoteTranscriber, WorkerSetup,
};
use serde_json::{Value, json};

const FAKE: &str = env!("CARGO_BIN_EXE_audie-worker-fake");
/// For what must come back by itself. Long, because the computer may be busy.
const LONG: Duration = Duration::from_secs(60);

fn setup(mode: &str, deadline: Duration) -> WorkerSetup {
    let program = Program {
        path: FAKE.into(),
        args: vec![mode.into()],
        build: "test".into(),
    };
    let allowance = Allowance {
        floor: deadline,
        times: 0,
    };
    let patience = Patience {
        gpu: allowance,
        cpu: allowance,
    };
    let mut setup = WorkerSetup::new(program, patience);
    setup.limits.opening = LONG;
    setup
}

fn load(fault: Option<&str>) -> Load<Value> {
    Load {
        config: json!({ "fault": fault, "lock": null, "progress": null }),
        device: Device::Auto,
    }
}

fn ears(fault: Option<&str>, deadline: Duration) -> Result<RemoteTranscriber, SpeechError> {
    let setup = setup("transcriber", deadline);
    RemoteTranscriber::load(setup, &load(fault), &Cancel::new())
}

fn voice(fault: Option<&str>, deadline: Duration) -> RemoteSynthesizer {
    let setup = setup("synthesizer", deadline);
    RemoteSynthesizer::load(setup, &load(fault), &Cancel::new()).unwrap()
}

fn hear(ears: &mut RemoteTranscriber) -> Result<String, SpeechError> {
    let language = Some("pt-BR".to_owned());
    let options = SttOptions { language };
    let heard = ears.transcribe(&[0.5, 0.25, -1.0, 1.0], &options, &Cancel::new())?;
    assert_eq!(heard.language, options.language);
    Ok(heard.text.into_exposed())
}

fn request(text: &str) -> TtsRequest {
    TtsRequest {
        text: UserText::new(text),
        voice: "ana".into(),
        language: None,
        speed: Speed::NORMAL,
    }
}

/// Keeps what it gets, and does `then` at each sound.
struct Sink<F> {
    sound: Vec<f32>,
    words: Vec<WordMark>,
    then: F,
}

impl<F: FnMut() -> Flow> Sink<F> {
    fn new(then: F) -> Self {
        Self {
            sound: vec![],
            words: vec![],
            then,
        }
    }
}

impl<F: FnMut() -> Flow> TtsSink for Sink<F> {
    fn audio(&mut self, pcm: &[f32], rate: u32) -> Flow {
        assert_eq!(rate, 24_000);
        self.sound.extend(pcm);
        (self.then)()
    }

    fn word(&mut self, word: WordMark) {
        self.words.push(word);
    }
}

fn speaks(voice: &mut RemoteSynthesizer) {
    let mut sink = Sink::new(|| Flow::Continue);
    voice
        .synthesize(&request("ol\u{e1} mundo"), &mut sink, &Cancel::new())
        .unwrap();
    assert_eq!(sink.sound.len(), 48_000);
    assert!(sink.sound[..24_000].iter().all(|sample| *sample == 0.0));
    assert!(sink.sound[24_000..].iter().all(|sample| *sample == 1.0));
    let mundo = WordMark {
        text: 5..10,
        samples: 24_000..48_000,
    };
    assert_eq!(sink.words.len(), 2);
    assert_eq!(sink.words[1], mundo);
}

#[test]
fn a_transcriber_works_through_a_process() {
    let mut ears = ears(None, LONG).unwrap();
    assert_eq!(ears.info().languages, ["pt-BR"]);
    assert_eq!(hear(&mut ears).unwrap(), "4 samples, sum 0.75, gpu, job 1");
    assert_eq!(hear(&mut ears).unwrap(), "4 samples, sum 0.75, gpu, job 2");
}

#[test]
fn ten_minutes_of_sound_arrive_whole() {
    let mut ears = ears(None, LONG).unwrap();
    let pcm = vec![1.0; 16_000 * 600];
    let heard = ears.transcribe(&pcm, &SttOptions::default(), &Cancel::new());
    let text = heard.unwrap().text.into_exposed();
    assert_eq!(text, "9600000 samples, sum 9600000, gpu, job 1");
}

#[test]
fn a_synthesizer_works_through_a_process() {
    let mut voice = voice(None, LONG);
    assert_eq!(voice.info().voices[0].id, "ana");
    speaks(&mut voice);
    speaks(&mut voice);
}

#[test]
fn an_error_of_the_engine_comes_back_as_it_is() {
    let missing = ears(Some("missing"), LONG).err();
    assert_eq!(missing, Some(SpeechError::ModelMissing));

    let mut voice = voice(None, LONG);
    let mut request = request("oi");
    request.voice = "nobody".into();
    let mut sink = Sink::new(|| Flow::Continue);
    let error = voice.synthesize(&request, &mut sink, &Cancel::new());
    let nobody = "nobody".into();
    assert_eq!(error, Err(SpeechError::UnknownVoice { voice: nobody }));
    speaks(&mut voice);
}

#[test]
fn a_gpu_that_fails_in_any_way_hands_the_job_to_the_cpu() {
    for fault in ["gpu-driver", "gpu-crash", "gpu-error"] {
        let mut ears = ears(Some(fault), LONG).unwrap();
        for job in 1..=2 {
            let text = hear(&mut ears).unwrap();
            assert_eq!(
                text,
                format!("4 samples, sum 0.75, cpu, job {job}"),
                "{fault}"
            );
        }
        assert_eq!(ears.device(), Device::CpuOnly);
    }
}

#[test]
fn a_gpu_that_hangs_hands_the_job_to_the_cpu() {
    let mut ears = ears(Some("gpu-hang"), Duration::from_secs(3)).unwrap();
    assert_eq!(hear(&mut ears).unwrap(), "4 samples, sum 0.75, cpu, job 1");
}

#[test]
fn a_crash_on_the_cpu_is_not_tried_again() {
    let mut ears = ears(Some("cpu-crash"), LONG).unwrap();
    for _ in 0..2 {
        let error = hear(&mut ears).unwrap_err();
        assert_eq!(error.code(), "engine_stopped");
        #[cfg(unix)]
        assert!(error.to_string().contains("signal: 6"), "{error}");
    }
    assert_eq!(ears.device(), Device::Auto);
}

#[test]
fn a_crash_in_the_middle_of_the_sound_ends_the_reading() {
    let mut voice = voice(Some("crash"), LONG);
    let mut sink = Sink::new(|| Flow::Continue);
    let error = voice.synthesize(&request("um dois"), &mut sink, &Cancel::new());
    assert_eq!(error.unwrap_err().code(), "engine_stopped");
    // What was heard is not said again by a second try.
    assert_eq!(sink.sound.len(), 24_000);
}

#[test]
fn a_hang_in_the_middle_ends_at_the_deadline() {
    let mut voice = voice(Some("hang"), Duration::from_millis(500));
    let mut sink = Sink::new(|| Flow::Continue);
    let error = voice.synthesize(&request("um dois"), &mut sink, &Cancel::new());
    let detail = error.unwrap_err().to_string();
    assert!(detail.contains("did not answer in 500ms"), "{detail}");
}

#[test]
fn a_panic_does_not_take_the_text_to_the_log() {
    let mut voice = voice(Some("panic"), LONG);
    let lines = logged(|| {
        let mut sink = Sink::new(|| Flow::Continue);
        let text = request("segredo");
        let error = voice.synthesize(&text, &mut sink, &Cancel::new());
        assert!(!error.unwrap_err().to_string().contains("segredo"));
    });
    assert!(lines.contains("panicked at"), "{lines}");
    assert!(!lines.contains("segredo"), "{lines}");
}

#[test]
fn a_sink_that_stops_ends_the_job_and_keeps_the_worker() {
    let mut voice = voice(Some("wait-for-cancel"), LONG);
    let mut sink = Sink::new(|| Flow::Stop);
    let long = request(&"palavra ".repeat(500));
    voice.synthesize(&long, &mut sink, &Cancel::new()).unwrap();
    assert!(sink.sound.len() <= 24_000, "one piece, and no more");
    speaks(&mut voice);
}

#[test]
fn cancelling_reaches_the_engine_and_keeps_the_worker() {
    let mut voice = voice(Some("wait-for-cancel"), LONG);
    let cancel = Cancel::new();
    let asked = cancel.clone();
    let mut pieces = 0;
    let mut sink = Sink::new(move || {
        pieces += 1;
        // The last piece of the word, so the engine finds out from `cancel` and not from its sink.
        if pieces == 2 {
            asked.cancel();
        }
        Flow::Continue
    });
    let error = voice.synthesize(&request("um dois"), &mut sink, &cancel);
    assert_eq!(error, Err(SpeechError::Cancelled));
    // Another process would wait for a cancel again.
    speaks(&mut voice);
}

#[test]
fn a_cancelled_job_that_ignores_it_is_killed() {
    let mut voice = voice(Some("hang"), LONG);
    let cancel = Cancel::new();
    let asked = cancel.clone();
    let mut sink = Sink::new(move || {
        asked.cancel();
        Flow::Continue
    });
    let before = Instant::now();
    let error = voice.synthesize(&request("um dois"), &mut sink, &cancel);
    assert_eq!(error, Err(SpeechError::Cancelled));
    assert!(before.elapsed() < LONG);
}

#[test]
fn an_engine_waits_for_a_sink_that_is_behind() {
    let folder = tempfile::tempdir().unwrap();
    let progress = folder.path().join("progress");
    let mut load = load(None);
    load.config["progress"] = json!(progress);
    let setup = setup("synthesizer", LONG);
    let mut voice = RemoteSynthesizer::load(setup, &load, &Cancel::new()).unwrap();

    let mut other = self::voice(None, LONG);
    let text = vec!["a"; 300].join(" ");
    let text = request(&text);
    let (mut heard, mut most_ahead) = (0, 0);
    let mut sink = Sink::new(|| {
        // Two pieces of sound for each word.
        heard += 1;
        if heard == 1 {
            // Holds the first piece for as long as an engine that is not held takes to say it all.
            let mut quick = Sink::new(|| Flow::Continue);
            other.synthesize(&text, &mut quick, &Cancel::new()).unwrap();
        }
        let made = fs::read(&progress).map_or(0, |made| made.len());
        most_ahead = most_ahead.max(made.saturating_sub(heard / 2));
        Flow::Continue
    });
    voice.synthesize(&text, &mut sink, &Cancel::new()).unwrap();
    assert_eq!(sink.words.len(), 300);
    assert_eq!(heard, 600);
    assert!(most_ahead <= 10, "{most_ahead} seconds of sound waiting");
}

#[test]
fn a_worker_that_writes_a_lot_to_stderr_is_not_held() {
    let mut ears = ears(Some("noisy"), LONG).unwrap();
    hear(&mut ears).unwrap();
}

#[test]
fn a_program_that_is_not_a_worker_is_refused_at_once() {
    let setup = setup("garbage", LONG);
    let error = RemoteTranscriber::load(setup, &load(None), &Cancel::new()).err();
    let detail = error.unwrap().to_string();
    assert!(detail.contains("sent something else"), "{detail}");
}

#[test]
fn another_build_is_refused() {
    let setup = setup("old-build", LONG);
    let error = RemoteSynthesizer::load(setup, &load(None), &Cancel::new()).err();
    let detail = error.unwrap().to_string();
    assert!(detail.contains("build older"), "{detail}");
}

#[test]
fn a_program_that_does_not_exist_is_an_error() {
    let mut setup = setup("transcriber", LONG);
    setup.launcher = Box::new(Program {
        path: PathBuf::from("/nowhere/audie"),
        args: vec![],
        build: "test".into(),
    });
    let error = RemoteTranscriber::load(setup, &load(None), &Cancel::new()).err();
    assert_eq!(error.unwrap().code(), "engine_stopped");
}

#[test]
fn a_program_that_never_answers_hangs_and_is_killed() {
    let mut setup = setup("deaf", LONG);
    setup.limits = Limits {
        opening: Duration::from_millis(300),
        ..Limits::default()
    };
    let mut load = load(None);
    load.device = Device::CpuOnly;
    let error = RemoteTranscriber::load(setup, &load, &Cancel::new()).err();
    let detail = error.unwrap().to_string();
    assert!(detail.contains("did not answer in 300ms"), "{detail}");
}

#[test]
fn an_idle_worker_ends_and_the_next_job_starts_another() {
    let mut setup = setup("transcriber", LONG);
    let start = Instant::now();
    let passed = Arc::new(Mutex::new(Duration::ZERO));
    let clock = Arc::clone(&passed);
    setup.now = Arc::new(move || start + *clock.lock().unwrap());
    let mut ears = RemoteTranscriber::load(setup, &load(None), &Cancel::new()).unwrap();
    hear(&mut ears).unwrap();
    assert!(!ears.end_if_idle());
    *passed.lock().unwrap() += Limits::default().idle;
    assert!(ears.end_if_idle());
    ears.prepare().unwrap();
    assert_eq!(hear(&mut ears).unwrap(), "4 samples, sum 0.75, gpu, job 1");
}

/// The lock on `path` is free only once the process that held it is gone.
fn wait_until_free(path: PathBuf) {
    let (free, freed) = mpsc::channel();
    thread::spawn(move || {
        fs::File::open(path).unwrap().lock().unwrap();
        free.send(()).unwrap();
    });
    freed.recv_timeout(LONG).expect("the worker is still there");
}

#[test]
fn dropping_the_client_ends_a_worker_and_gives_its_files_back() {
    let folder = tempfile::tempdir().unwrap();
    let lock = folder.path().join("lock");
    let mut load = load(None);
    load.config["lock"] = json!(lock);
    let setup = setup("synthesizer", LONG);
    let voice = RemoteSynthesizer::load(setup, &load, &Cancel::new()).unwrap();
    let file = fs::File::open(&lock).unwrap();
    assert!(file.try_lock().is_err(), "the worker holds it");
    drop(voice);
    assert!(file.try_lock().is_ok(), "gone before drop returns");
}

#[test]
fn a_hung_worker_does_not_outlive_an_app_that_is_killed() {
    let folder = tempfile::tempdir().unwrap();
    let lock = folder.path().join("lock");
    let mut app = Command::new(FAKE)
        .arg("app")
        .arg(&lock)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(app.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    assert_eq!(line, "speaking\n");
    assert!(fs::File::open(&lock).unwrap().try_lock().is_err());
    // No warning and no clean-up, as when the app crashes.
    app.kill().unwrap();
    app.wait().unwrap();
    wait_until_free(lock);
}

/// What `body` logs from any thread.
fn logged(body: impl FnOnce()) -> String {
    let log = Arc::new(Log::default());
    // The threads of the worker log from outside this one, so it has to be the global one. It is the
    // only test that reads the log, and it looks for what no other test writes.
    tracing::subscriber::set_global_default(Arc::clone(&log)).unwrap();
    body();
    let lines = log.0.lock().unwrap();
    lines.join("\n")
}

#[derive(Default)]
struct Log(Mutex<Vec<String>>);

impl tracing::Subscriber for Log {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }

    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}

    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}

    fn event(&self, event: &tracing::Event<'_>) {
        let mut line = String::new();
        event.record(
            &mut |field: &tracing::field::Field, value: &dyn std::fmt::Debug| {
                line.push_str(&format!("{field}={value:?} "));
            },
        );
        self.0.lock().unwrap().push(line);
    }

    fn enter(&self, _: &tracing::span::Id) {}

    fn exit(&self, _: &tracing::span::Id) {}
}
