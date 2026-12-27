//! Stands in for the app started as a worker: engines that work, and that fail in every way.
//!
//! Its messages show nothing of the user, because there is no user: the tests write them.

use std::io::{self, Write};
use std::path::PathBuf;
use std::time::Duration;
use std::{env, fs, process, thread};

use audie_speech::{
    Cancel, Flow, Runs, SpeechError, Speed, SttOptions, Synthesizer, SynthesizerInfo, Transcriber,
    TranscriberInfo, Transcript, TtsRequest, TtsSink, VoiceInfo, WordMark, WordTiming,
};
use audie_user_text::UserText;
use audie_worker::process::Program;
use audie_worker::{
    Device, Load, Loaded, Patience, RemoteSynthesizer, WorkerSetup, serve_synthesizer,
    serve_transcriber,
};
use serde::{Deserialize, Serialize};

const BUILD: &str = "test";

#[derive(Clone, Serialize, Deserialize)]
struct Config {
    /// What to do, when it is not to work.
    fault: Option<String>,
    /// Held locked for as long as the process lives.
    lock: Option<PathBuf>,
    /// Gets one byte for each second of sound made.
    progress: Option<PathBuf>,
}

impl Config {
    fn has(&self, fault: &str) -> bool {
        self.fault.as_deref() == Some(fault)
    }
}

fn main() {
    let mut args = env::args().skip(1);
    match args.next().as_deref() {
        Some("transcriber") => serve_transcriber(BUILD, load_transcriber),
        Some("synthesizer") => serve_synthesizer(BUILD, load_synthesizer),
        Some("old-build") => serve_synthesizer("older", load_synthesizer),
        Some("garbage") => {
            writeln!(io::stdout(), "Loading the model, please wait").ok();
            sleep_forever()
        }
        Some("deaf") => sleep_forever(),
        Some("app") => app(args.next().map(PathBuf::from)),
        _ => process::exit(2),
    }
}

/// An app in the middle of a reading, for the test that kills it.
fn app(lock: Option<PathBuf>) {
    let program = Program {
        path: env::current_exe().unwrap_or_default(),
        args: vec!["synthesizer".into()],
        build: BUILD.into(),
    };
    let fault = Some("hang".into());
    let load = Load {
        config: Config {
            fault,
            lock,
            progress: None,
        },
        device: Device::Auto,
    };
    let setup = WorkerSetup::new(program, Patience::SYNTHESIS);
    let cancel = Cancel::new();
    let Ok(mut voice) = RemoteSynthesizer::load(setup, &load, &cancel) else {
        process::exit(3)
    };
    let request = TtsRequest {
        text: UserText::new("one"),
        voice: String::new(),
        language: None,
        speed: Speed::NORMAL,
    };
    let ended = voice.synthesize(&request, &mut Announce, &cancel);
    process::exit(if ended.is_ok() { 0 } else { 4 });
}

/// Says that the sound started.
struct Announce;

impl TtsSink for Announce {
    fn audio(&mut self, _: &[f32], _: u32) -> Flow {
        writeln!(io::stdout(), "speaking").ok();
        Flow::Continue
    }

    fn word(&mut self, _: WordMark) {}
}

fn load_transcriber(load: Load<Config>) -> Result<Loaded<dyn Transcriber>, SpeechError> {
    let on_gpu = start(&load)?;
    let engine = Box::new(Ears {
        config: load.config,
        on_gpu,
        jobs: 0,
    });
    Ok(Loaded { engine, on_gpu })
}

fn load_synthesizer(load: Load<Config>) -> Result<Loaded<dyn Synthesizer>, SpeechError> {
    let on_gpu = start(&load)?;
    if let Some(lock) = &load.config.lock {
        let held = fs::File::create(lock).and_then(|file| file.lock().map(|()| file));
        // Leaked, so it stays open until the process is gone.
        Box::leak(Box::new(held));
    }
    let engine = Box::new(Voice {
        config: load.config,
        jobs: 0,
    });
    Ok(Loaded { engine, on_gpu })
}

/// Whether there is a GPU to use, after the faults that happen while loading.
fn start(load: &Load<Config>) -> Result<bool, SpeechError> {
    let config = &load.config;
    // What native code does in places, and must not reach the protocol.
    writeln!(io::stdout(), "ggml: found 1 device").ok();
    if config.has("missing") {
        return Err(SpeechError::ModelMissing);
    }
    let on_gpu = load.device == Device::Auto && !config.has("cpu-crash");
    if on_gpu && config.has("gpu-driver") {
        process::abort();
    }
    Ok(on_gpu)
}

struct Ears {
    config: Config,
    on_gpu: bool,
    jobs: usize,
}

impl Transcriber for Ears {
    fn info(&self) -> TranscriberInfo {
        TranscriberInfo {
            languages: vec!["pt-BR".into()],
            detects_language: true,
            runs: Runs::OnDevice,
        }
    }

    /// Writes how much it heard and where, so the test can tell what answered.
    fn transcribe(
        &mut self,
        pcm: &[f32],
        options: &SttOptions,
        _: &Cancel,
    ) -> Result<Transcript, SpeechError> {
        self.jobs += 1;
        if self.config.has("cpu-crash") {
            writeln!(io::stderr(), "GGML_ASSERT(ok) failed").ok();
            process::abort();
        }
        if self.on_gpu {
            match self.config.fault.as_deref() {
                Some("gpu-crash") => process::abort(),
                Some("gpu-hang") => sleep_forever(),
                Some("gpu-error") => {
                    let detail = "the device was lost".into();
                    return Err(SpeechError::Failed { detail });
                }
                _ => {}
            }
        }
        if self.config.has("noisy") {
            // More than a pipe holds.
            let line = "x".repeat(1000);
            for _ in 0..1000 {
                writeln!(io::stderr(), "{line}").ok();
            }
        }
        let sum: f32 = pcm.iter().sum();
        let place = if self.on_gpu { "gpu" } else { "cpu" };
        let text = format!(
            "{} samples, sum {sum}, {place}, job {}",
            pcm.len(),
            self.jobs
        );
        Ok(Transcript {
            text: UserText::new(text),
            language: options.language.clone(),
        })
    }
}

struct Voice {
    config: Config,
    jobs: usize,
}

impl Voice {
    const RATE: u32 = 24_000;
}

impl Synthesizer for Voice {
    fn info(&self) -> SynthesizerInfo {
        SynthesizerInfo {
            voices: vec![VoiceInfo {
                id: "ana".into(),
                name: "Ana".into(),
                language: "pt-BR".into(),
            }],
            word_timing: WordTiming::WithAudio,
            runs: Runs::OnDevice,
        }
    }

    /// One second of sound for each word, with its number as every sample.
    fn synthesize(
        &mut self,
        request: &TtsRequest,
        sink: &mut dyn TtsSink,
        cancel: &Cancel,
    ) -> Result<(), SpeechError> {
        self.jobs += 1;
        let text = request.text.expose();
        if self.config.has("panic") {
            // As a failed slice of a string may do, the message quotes the text.
            #[allow(clippy::panic, reason = "the panic of an engine is what is tested")]
            {
                panic!("cannot read {text}");
            }
        }
        if request.voice == "nobody" {
            let voice = request.voice.clone();
            return Err(SpeechError::UnknownVoice { voice });
        }
        let second = u64::from(Self::RATE);
        let mut at = 0;
        for (n, word) in (0_u16..).zip(text.split(' ')) {
            if cancel.is_cancelled() {
                return Err(SpeechError::Cancelled);
            }
            let sound = vec![f32::from(n); Self::RATE as usize];
            if sink.audio(&sound, Self::RATE) == Flow::Stop {
                return Err(SpeechError::Cancelled);
            }
            if let Some(progress) = &self.config.progress {
                fs::write(progress, vec![b'.'; usize::from(n) + 1]).ok();
            }
            let start = u64::from(n) * second;
            sink.word(WordMark {
                text: at..at + word.len(),
                samples: start..start + second,
            });
            at += word.len() + 1;
            match self.config.fault.as_deref() {
                Some("crash") => process::abort(),
                Some("hang") => sleep_forever(),
                // Only once, so that a second job says whether the process is the same.
                Some("wait-for-cancel") if self.jobs == 1 => {
                    while !cancel.is_cancelled() {
                        thread::sleep(Duration::from_millis(1));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}

/// Without reading anything: the thread that watches stdin is what must end this.
fn sleep_forever() -> ! {
    loop {
        thread::sleep(Duration::from_secs(3600));
    }
}
