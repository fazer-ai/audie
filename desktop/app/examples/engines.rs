//! Speaks a sentence and dictates it back, with the workers of a built app and real models. It is
//! silent: the sound goes from one engine to the other.
//!
//! ```sh
//! cargo run -p audie-app --example engines -- <app> <canora folder> <espeak folder> <parakeet file>
//! ```

#![allow(clippy::print_stdout, reason = "it is a command")]

use std::error::Error;
use std::path::PathBuf;
use std::time::Instant;

use audie_speech::{
    Cancel, Flow, Speed, SttOptions, Synthesizer as _, TRANSCRIPTION_RATE, Transcriber as _,
    TtsRequest, TtsSink, WordMark,
};
use audie_user_text::UserText;
use audie_worker::process::Program;
use audie_worker::{Device, Load, Patience, RemoteSynthesizer, RemoteTranscriber, WorkerSetup};
use serde_json::{Value, json};

const TEXT: &str =
    "Bom dia, preciso marcar uma reunião com o cliente na terça-feira às dez horas da manhã.";

#[derive(Default)]
struct Sound {
    pcm: Vec<f32>,
    rate: u32,
    words: usize,
}

impl TtsSink for Sound {
    fn audio(&mut self, pcm: &[f32], rate: u32) -> Flow {
        self.pcm.extend_from_slice(pcm);
        self.rate = rate;
        Flow::Continue
    }

    fn word(&mut self, _: WordMark) {
        self.words += 1;
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [app, voices, espeak, dictation] = paths.as_slice() else {
        return Err("app, canora folder, espeak folder and parakeet file".into());
    };
    let setup = |argument: &str, patience| {
        WorkerSetup::new(
            Program {
                path: app.clone(),
                args: vec![argument.into()],
                build: env!("CARGO_PKG_VERSION").to_owned(),
            },
            patience,
        )
    };
    let load = |config: Value| Load {
        config,
        device: Device::Auto,
    };
    let cancel = Cancel::new();

    let start = Instant::now();
    let config = json!({
        "kind": "Canora",
        "folder": voices,
        "espeak": { "program": espeak.join("espeak-ng"), "data": espeak.join("espeak-ng-data") },
    });
    let setup_voices = setup("--speech-worker=tts", Patience::SYNTHESIS);
    let mut voice = RemoteSynthesizer::load(setup_voices, &load(config), &cancel)?;
    println!("voice loaded in {:.1?}", start.elapsed());

    let request = TtsRequest {
        text: UserText::new(TEXT),
        voice: "pf_beatriz".to_owned(),
        language: None,
        speed: Speed::NORMAL,
    };
    let start = Instant::now();
    let mut sound = Sound::default();
    voice.synthesize(&request, &mut sound, &cancel)?;
    let seconds = sound.pcm.len() as f64 / f64::from(sound.rate);
    println!(
        "{seconds:.1} s of speech and {} words in {:.1?}",
        sound.words,
        start.elapsed()
    );

    let start = Instant::now();
    let config = json!({ "file": dictation });
    let setup_dictation = setup("--speech-worker=stt", Patience::TRANSCRIPTION);
    let mut ear = RemoteTranscriber::load(setup_dictation, &load(config), &cancel)?;
    println!(
        "dictation loaded in {:.1?} on {:?}",
        start.elapsed(),
        ear.device()
    );

    let start = Instant::now();
    let pcm = resample(&sound.pcm, sound.rate);
    let heard = ear.transcribe(&pcm, &SttOptions::default(), &cancel)?;
    println!("in {:.1?}: {}", start.elapsed(), heard.text.expose());
    Ok(())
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
