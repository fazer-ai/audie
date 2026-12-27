//! The real engine with real models and real speech. It plays and records nothing.
//!
//! `AUDIE_STT_DIR` holds `parakeet-ultra-Q8_0.gguf` and `silero-vad-v6.2-F32.gguf` (both from
//! huggingface.co/handy-computer), and two recordings in 16 kHz mono made on a Mac from the texts
//! below: `say -v Luciana --file-format=WAVE --data-format=LEI16@16000 -o short.wav "$TEXT"`, and
//! the same for `long.wav`.
//!
//! ```text
//! AUDIE_STT_DIR=... cargo test -p audie-stt-ggml --test real_models -- --ignored --test-threads=1
//! ```

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "clippy only knows the functions marked as tests, not their helpers"
)]

use std::path::PathBuf;
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant};

use audie_dictation::chunking::LoadDetector;
use audie_dictation::vad::{Smoothing, SpeechDetector, SpeechGate};
use audie_speech::{Cancel, SpeechError, SttOptions, Transcriber};
use audie_stt_ggml::{Compute, GgmlTranscriber, Runtime, decode_clip};

const SHORT: &str =
    "Bom dia. Preciso marcar uma reunião com o cliente na terça-feira às dez horas da manhã.";
const LONG: &str = include_str!("long.txt");

fn file(name: &str) -> PathBuf {
    PathBuf::from(std::env::var("AUDIE_STT_DIR").expect("AUDIE_STT_DIR")).join(name)
}

fn runtime() -> Runtime {
    static RUNTIME: OnceLock<Runtime> = OnceLock::new();
    *RUNTIME.get_or_init(|| Runtime::start(Compute::Gpu).unwrap())
}

fn parakeet(compute: Compute) -> GgmlTranscriber {
    runtime()
        .load_transcriber(&file("parakeet-ultra-Q8_0.gguf"), compute)
        .unwrap()
}

fn silero() -> LoadDetector {
    Box::new(|| {
        let detector = runtime().load_detector(&file("silero-vad-v6.2-F32.gguf"))?;
        Ok(Box::new(detector))
    })
}

fn recording(name: &str) -> Vec<f32> {
    let mut wav = hound::WavReader::open(file(name)).unwrap();
    assert_eq!((wav.spec().sample_rate, wav.spec().channels), (16_000, 1));
    wav.samples::<i16>()
        .map(|sample| f32::from(sample.unwrap()) / 32_768.0)
        .collect()
}

/// Quiet noise, as a microphone gives in a silent room. The same on every run.
fn room_noise(samples: usize) -> Vec<f32> {
    let mut state = 1_u32;
    (0..samples)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (f32::from((state >> 16) as u16) / 65_535.0 - 0.5) * 0.004
        })
        .collect()
}

fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(Into::into)
        .collect()
}

/// Word error rate: the words changed, missing or added, for each word that was said.
fn error_rate(said: &str, heard: &str) -> f64 {
    let (said, heard) = (words(said), words(heard));
    let mut row: Vec<usize> = (0..=heard.len()).collect();
    for (i, wanted) in said.iter().enumerate() {
        let mut diagonal = std::mem::replace(&mut row[0], i + 1);
        for (j, got) in heard.iter().enumerate() {
            let here = (diagonal + usize::from(wanted != got)).min(row[j].min(row[j + 1]) + 1);
            diagonal = std::mem::replace(&mut row[j + 1], here);
        }
    }
    row[heard.len()] as f64 / said.len() as f64
}

fn hear(engine: &mut GgmlTranscriber, pcm: &[f32]) -> String {
    let heard = engine.transcribe(pcm, &SttOptions::default(), &Cancel::new());
    heard.unwrap().text.into_exposed()
}

#[test]
#[ignore = "needs models and recordings, see the top of the file"]
fn portuguese_speech_becomes_its_text_on_both_processors() {
    let pcm = recording("short.wav");
    for compute in [Compute::Gpu, Compute::Cpu] {
        let mut engine = parakeet(compute);
        let heard = hear(&mut engine, &pcm);
        assert!(error_rate(SHORT, &heard) <= 0.1, "{compute:?}: {heard}");
    }
}

#[test]
#[ignore = "needs models and recordings, see the top of the file"]
fn silence_gives_no_text() {
    let mut engine = parakeet(Compute::Gpu);
    for seconds in [1, 5, 30] {
        let samples = seconds * 16_000;
        assert_eq!(hear(&mut engine, &vec![0.0; samples]), "", "{seconds} s");
        assert_eq!(hear(&mut engine, &room_noise(samples)), "", "{seconds} s");
    }
    for samples in [0, 1, 159, 160, 1_600] {
        assert_eq!(hear(&mut engine, &vec![0.0; samples]), "", "{samples}");
    }
}

#[test]
#[ignore = "needs models and recordings, see the top of the file"]
fn the_region_of_a_language_is_taken_and_a_language_it_lacks_is_refused() {
    let mut engine = parakeet(Compute::Gpu);
    assert!(engine.info().languages.contains(&"pt".into()));
    assert!(engine.info().detects_language);
    let pcm = recording("short.wav");
    let mut ask = |language: &str| {
        let language = Some(language.to_owned());
        engine.transcribe(&pcm, &SttOptions { language }, &Cancel::new())
    };
    let heard = ask("pt-BR").unwrap();
    assert_eq!(heard.language.as_deref(), Some("pt"));
    assert!(error_rate(SHORT, heard.text.expose()) <= 0.1);
    assert_eq!(
        ask("ja"),
        Err(SpeechError::UnsupportedLanguage {
            language: "ja".into()
        })
    );
}

#[test]
#[ignore = "needs models and recordings, see the top of the file"]
fn a_long_recording_is_cut_and_keeps_every_sentence() {
    let mut engine = parakeet(Compute::Gpu);
    let heard = decode_clip(
        &recording("long.wav"),
        SttOptions::default(),
        silero(),
        &mut engine,
        &mut Cancel::new(),
    )
    .unwrap();
    let rate = error_rate(LONG, heard.text.expose());
    assert!(rate <= 0.1, "{rate}: {}", heard.text.expose());
}

#[test]
#[ignore = "needs models and recordings, see the top of the file"]
fn a_cancel_in_the_middle_gives_no_text_and_the_engine_still_works() {
    let mut engine = parakeet(Compute::Gpu);
    let (long, cancel) = (recording("long.wav"), Cancel::new());
    // The first run also prepares the engine, so it says nothing about the next.
    hear(&mut engine, &long);
    let started = Instant::now();
    hear(&mut engine, &long);
    let whole = started.elapsed();

    let started = Instant::now();
    let heard = thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(Duration::from_millis(50));
            cancel.cancel();
        });
        engine.transcribe(&long, &SttOptions::default(), &cancel)
    });
    let cancelled = started.elapsed();
    assert_eq!(heard, Err(SpeechError::Cancelled));
    assert!(cancelled < whole / 2, "{cancelled:?} of {whole:?}");

    let next = hear(&mut engine, &recording("short.wav"));
    assert!(error_rate(SHORT, &next) <= 0.1, "{next}");
}

#[test]
#[ignore = "needs models and recordings, see the top of the file"]
fn the_detector_tells_speech_from_noise_and_scores_the_same_in_pieces() {
    let mut detector = runtime()
        .load_detector(&file("silero-vad-v6.2-F32.gguf"))
        .unwrap();
    let frame = detector.frame_samples().get();
    let mut pcm = recording("short.wav");
    pcm.truncate(pcm.len() / frame * frame);

    let whole = detector.score(&pcm).unwrap();
    assert_eq!(whole.len(), pcm.len() / frame);
    assert!(whole.iter().filter(|score| **score > 0.5).count() > whole.len() / 2);

    detector.reset();
    let pieces: Vec<f32> = pcm
        .chunks(frame * 7)
        .flat_map(|piece| detector.score(piece).unwrap())
        .collect();
    assert_eq!(pieces, whole);

    detector.reset();
    let noise = detector.score(&room_noise(frame * 100)).unwrap();
    assert!(noise.iter().all(|score| *score < 0.3), "{noise:?}");
}

#[test]
#[ignore = "needs models and recordings, see the top of the file"]
fn the_gate_drops_the_silence_around_speech() {
    let speech = recording("short.wav");
    let mut pcm = room_noise(5 * 16_000);
    pcm.extend_from_slice(&speech);
    pcm.extend(room_noise(5 * 16_000));

    let detector = silero()().unwrap();
    let mut gate = SpeechGate::new(detector, Smoothing::BATCH);
    let frame = gate.frame_samples().get();
    let mut kept = Vec::new();
    for frame in pcm.chunks_exact(frame) {
        kept.extend_from_slice(gate.push(frame).unwrap_or_default());
    }
    assert!(gate.failure().is_none());
    assert!(kept.len() < speech.len() + 2 * 16_000, "{}", kept.len());

    let heard = hear(&mut parakeet(Compute::Gpu), &kept);
    assert!(error_rate(SHORT, &heard) <= 0.1, "{heard}");
}
