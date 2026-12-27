//! The real models and the real espeak-ng. Nothing is played: the sound goes to WAV files.
//!
//! `AUDIE_TTS_FILES` is a folder with `kokoro` and `canora` (the files of each `Model`), `espeak-ng`
//! (the program and its `espeak-ng-data`) and `wav`, where the sound is written:
//!
//! ```sh
//! AUDIE_TTS_FILES=<folder> cargo test --release -p audie-tts-onnx --test real_models -- --ignored --nocapture --test-threads 1
//! ```

#![allow(
    clippy::unwrap_used,
    clippy::print_stdout,
    reason = "a test program, whose helpers clippy does not take for tests"
)]

use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use audie_speech::{Cancel, Flow, SpeechError, Speed, Synthesizer, TtsRequest, TtsSink, WordMark};
use audie_tts_onnx::{Espeak, Language, Model, OnnxRuntime, OnnxSynthesizer, Phonemizer};
use audie_user_text::UserText;

const PORTUGUESE: &str = "Olá! O 'MEC' e a ONU publicaram 2.026 páginas, et cetera, em 25/12. \
    \u{201c}Quem lê, ouve\u{201d}, disse a professora \u{2014} e o arquivo tinha só 10 megabytes.";
const ENGLISH: &str = "In 2026, the number of the items went up for a while. \
    \u{201c}It cost $3.50,\u{201d} she said (twice), and nobody asked why.";

/// ONNX Runtime starts once in a process, and the tests share one.
static RUNTIME: LazyLock<OnnxRuntime> = LazyLock::new(|| OnnxRuntime::start().unwrap());

fn files() -> PathBuf {
    std::env::var_os("AUDIE_TTS_FILES").unwrap().into()
}

fn espeak() -> Espeak {
    let folder = files().join("espeak-ng");
    Espeak::new(&folder.join("espeak-ng"), &folder.join("espeak-ng-data")).unwrap()
}

fn load(model: Model) -> OnnxSynthesizer {
    let folder = match model {
        Model::Kokoro => "kokoro",
        Model::Canora => "canora",
    };
    let threads = std::thread::available_parallelism().unwrap().get().min(8);
    let folder = files().join(folder);
    OnnxSynthesizer::load(&RUNTIME, model, &folder, Box::new(espeak()), threads).unwrap()
}

fn request(text: &str, voice: &str, speed: u16) -> TtsRequest {
    TtsRequest {
        text: UserText::new(text),
        voice: voice.into(),
        language: None,
        speed: Speed(speed),
    }
}

struct Kept {
    asked: Instant,
    first_sound: Option<Duration>,
    sound: Vec<f32>,
    words: Vec<WordMark>,
}

impl Kept {
    fn new() -> Self {
        Self {
            asked: Instant::now(),
            first_sound: None,
            sound: Vec::new(),
            words: Vec::new(),
        }
    }

    fn write(&self, file: &Path) {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 24_000,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut wav = hound::WavWriter::create(file, spec).unwrap();
        for sample in &self.sound {
            wav.write_sample(*sample).unwrap();
        }
        wav.finalize().unwrap();
    }
}

impl TtsSink for Kept {
    fn audio(&mut self, pcm: &[f32], rate: u32) -> Flow {
        assert_eq!(rate, 24_000);
        self.first_sound.get_or_insert(self.asked.elapsed());
        self.sound.extend_from_slice(pcm);
        Flow::Continue
    }

    fn word(&mut self, word: WordMark) {
        self.words.push(word);
    }
}

fn loudness(sound: &[f32]) -> f32 {
    (sound.iter().map(|s| s * s).sum::<f32>() / sound.len().max(1) as f32).sqrt()
}

/// In order, inside the sound, whole characters, and with sound in most of them.
fn check_words(text: &str, kept: &Kept) {
    let length = kept.sound.len() as u64;
    for pair in kept.words.windows(2) {
        assert!(pair[0].text.end <= pair[1].text.start, "{pair:?}");
        assert!(pair[0].samples.end <= pair[1].samples.start, "{pair:?}");
    }
    let whole = loudness(&kept.sound);
    let mut loud = 0;
    for word in &kept.words {
        let at = &word.samples;
        assert!(
            at.start < at.end && at.end <= length,
            "{word:?} of {length}"
        );
        assert!(text.get(word.text.clone()).is_some(), "{word:?}");
        let at = usize::try_from(at.start).unwrap()..usize::try_from(at.end).unwrap();
        loud += usize::from(loudness(&kept.sound[at]) > whole / 5.0);
    }
    assert!(loud * 10 >= kept.words.len() * 9, "{loud}");
    // No word written is left out.
    let mut unmarked = text.to_owned();
    for word in kept.words.iter().rev() {
        unmarked.replace_range(word.text.clone(), "");
    }
    assert!(!unmarked.contains(char::is_alphanumeric), "{unmarked}");
}

fn speak_at_every_speed(model: Model, voice: &str, text: &str) {
    let started = Instant::now();
    let mut engine = load(model);
    println!("{model:?} loaded in {:.1?}", started.elapsed());
    let mut normal = None;
    for speed in [100, 50, 75, 150, 200, 300, 400, 450] {
        let mut kept = Kept::new();
        engine
            .synthesize(&request(text, voice, speed), &mut kept, &Cancel::new())
            .unwrap();
        let seconds = kept.sound.len() as f32 / 24_000.0;
        println!(
            "{voice} {speed}%: {seconds:.2}s of sound, the first after {:.1?}, {} words",
            kept.first_sound.unwrap(),
            kept.words.len()
        );
        kept.write(&files().join(format!("wav/{model:?}-{voice}-{speed}.wav")));
        if speed == 100 {
            for word in &kept.words {
                let at = |sample: u64| sample as f32 / 24_000.0;
                let (from, to) = (at(word.samples.start), at(word.samples.end));
                println!("  {from:.2}..{to:.2} {}", &text[word.text.clone()]);
            }
        }
        check_words(text, &kept);
        let normal = *normal.get_or_insert(seconds);
        let expected = normal / Speed(speed).factor();
        assert!((seconds - expected).abs() < 0.1, "{seconds} for {expected}");
    }
}

#[test]
#[ignore = "needs the models: see the top of this file"]
fn canora_reads_portuguese() {
    speak_at_every_speed(Model::Canora, "pf_beatriz", PORTUGUESE);
}

#[test]
#[ignore = "needs the models: see the top of this file"]
fn kokoro_reads_english_and_portuguese() {
    speak_at_every_speed(Model::Kokoro, "af_heart", ENGLISH);
    speak_at_every_speed(Model::Kokoro, "pf_dora", PORTUGUESE);
}

#[test]
#[ignore = "needs the models: see the top of this file"]
fn a_long_text_is_one_sound() {
    let mut engine = load(Model::Canora);
    let text = [PORTUGUESE; 8].join(" ");
    let mut kept = Kept::new();
    let long = request(&text, "pm_rafael", 125);
    engine.synthesize(&long, &mut kept, &Cancel::new()).unwrap();
    kept.write(&files().join("wav/long.wav"));
    check_words(&text, &kept);
}

#[test]
#[ignore = "needs the models: see the top of this file"]
fn a_cancel_stops_the_network_in_the_middle() {
    let mut engine = load(Model::Kokoro);
    let text = [ENGLISH; 4].join(" ");
    let started = Instant::now();
    let whole = request(&text, "af_heart", 100);
    engine
        .synthesize(&whole, &mut Kept::new(), &Cancel::new())
        .unwrap();
    let whole_took = started.elapsed();

    let cancel = Cancel::new();
    let after = whole_took / 10;
    let mut kept = Kept::new();
    let (ended, cancelled) = std::thread::scope(|scope| {
        let cancelled = scope.spawn(|| {
            std::thread::sleep(after);
            cancel.cancel();
            Instant::now()
        });
        let ended = engine.synthesize(&whole, &mut kept, &cancel);
        (ended, cancelled.join().unwrap())
    });
    println!(
        "all of it takes {whole_took:.1?}, and it stops {:.1?} after the cancel",
        cancelled.elapsed()
    );
    assert_eq!(ended, Err(SpeechError::Cancelled));
    assert!(cancelled.elapsed() < whole_took / 2);
    // And the next one is spoken as if nothing had happened.
    let next = request("Hello there.", "af_heart", 100);
    let mut kept = Kept::new();
    engine.synthesize(&next, &mut kept, &Cancel::new()).unwrap();
    check_words("Hello there.", &kept);
}

#[test]
#[ignore = "needs espeak-ng: see the top of this file"]
fn a_kept_espeak_answers_as_a_new_one() {
    let segments = ["Olá", "2026", "#", "um dois", "日本語", "a\nb", ""];
    let mut kept = espeak();
    let together = kept.ipa(Language::BrazilianPortuguese, &segments).unwrap();
    println!("{together:?}");
    assert_eq!(together.len(), segments.len());
    for (segment, answer) in segments.iter().zip(&together) {
        let alone = espeak()
            .ipa(Language::BrazilianPortuguese, &[segment])
            .unwrap();
        assert_eq!(alone, [answer.as_str()], "{segment}");
    }
    // Far more than the pipes between the two hold.
    let long = "quem lê ouve e quem ouve lê ".repeat(10_000);
    let answer = kept.ipa(Language::BrazilianPortuguese, &[&long]).unwrap();
    println!("{} words", answer[0].split_whitespace().count());
    assert!(answer[0].split_whitespace().count() > 50_000);
}
