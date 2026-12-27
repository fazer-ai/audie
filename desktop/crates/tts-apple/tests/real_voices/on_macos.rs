//! Reads with the voices of this Mac, in silence: the sound stays in memory.
//!
//! `cargo test -p audie-tts-apple --test real_voices -- --ignored`
//!
//! It needs macOS with a pt-BR voice, so without `--ignored` it does nothing. The main thread runs
//! its loop, as the app does, while another one reads.

#![allow(
    clippy::expect_used,
    clippy::print_stdout,
    reason = "a test without the standard harness, which Clippy does not take for one"
)]

use std::time::{Duration, Instant};

use audie_speech::{Cancel, Flow, SpeechError, Speed, Synthesizer, TtsRequest, TtsSink, WordMark};
use audie_tts_apple::{AppleVoices, installed_voices, speed_range};
use audie_user_text::UserText;
use objc2_foundation::{NSDate, NSRunLoop};

const SENTENCE: &str = "Ontem à tarde eu saí para caminhar no parque perto de casa, \
    e muita gente aproveitava o fim do dia. O sol ainda estava alto.";

pub fn main() {
    if !std::env::args().any(|arg| arg == "--ignored") {
        println!("real_voices: ignored, it reads with the voices of this Mac");
        return;
    }
    let voices = installed_voices();
    println!("offered: {voices:#?}");
    let voice = voices
        .iter()
        .find(|v| v.language == "pt-BR")
        .expect("no pt-BR voice on this Mac")
        .id
        .as_str();

    refuses_the_main_thread(voice);
    refuses_an_unknown_voice();
    marks_land_on_the_sound(voice);
    accents_and_emoji_keep_their_place(voice);
    text_with_nothing_to_say_ends(voice);
    stops_and_cancels_midway(voice);
    for voice in voices
        .iter()
        .filter(|v| ["pt-BR", "en-US"].contains(&v.language.as_str()))
    {
        speeds_come_out(&voice.id);
    }
}

#[derive(Default)]
struct Memory {
    pcm: Vec<f32>,
    rate: u32,
    words: Vec<WordMark>,
    stop_after: Option<usize>,
    cancel_after: Option<(usize, Cancel)>,
}

impl TtsSink for Memory {
    fn audio(&mut self, pcm: &[f32], rate: u32) -> Flow {
        assert!(self.rate == 0 || self.rate == rate, "the rate changed");
        self.rate = rate;
        self.pcm.extend_from_slice(pcm);
        if let Some((_, cancel)) = self
            .cancel_after
            .as_ref()
            .filter(|(at, _)| self.pcm.len() >= *at)
        {
            cancel.cancel();
        }
        if self.stop_after.is_some_and(|at| self.pcm.len() >= at) {
            Flow::Stop
        } else {
            Flow::Continue
        }
    }

    fn word(&mut self, word: WordMark) {
        self.words.push(word);
    }
}

fn request(text: &str, voice: &str, speed: Speed) -> TtsRequest {
    TtsRequest {
        text: UserText::new(text),
        voice: voice.into(),
        language: None,
        speed,
    }
}

/// Reads on another thread while this one runs the main loop.
fn read_into(
    request: &TtsRequest,
    mut sink: Memory,
    cancel: &Cancel,
) -> (Result<(), SpeechError>, Memory) {
    std::thread::scope(|scope| {
        let reader = scope.spawn(move || {
            let result = AppleVoices.synthesize(request, &mut sink, cancel);
            (result, sink)
        });
        let started = Instant::now();
        while !reader.is_finished() {
            assert!(
                started.elapsed() < Duration::from_secs(60),
                "the read did not end"
            );
            NSRunLoop::mainRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(0.01));
        }
        reader.join().expect("the read panicked")
    })
}

/// A whole read, with what the engine contract asks of every one.
fn read(text: &str, voice: &str, speed: Speed) -> Memory {
    let (result, memory) = read_into(
        &request(text, voice, speed),
        Memory::default(),
        &Cancel::new(),
    );
    assert_eq!(result, Ok(()));
    let mut last = (0, 0);
    for word in &memory.words {
        assert!(!text[word.text.clone()].is_empty());
        assert!(
            word.text.start >= last.0 && word.samples.start >= last.1,
            "{word:?}"
        );
        assert!(word.samples.start <= word.samples.end, "{word:?}");
        assert!(word.samples.end <= memory.pcm.len() as u64, "{word:?}");
        last = (word.text.end, word.samples.end);
    }
    memory
}

fn spoken<'t>(text: &'t str, memory: &Memory) -> Vec<&'t str> {
    memory.words.iter().map(|w| &text[w.text.clone()]).collect()
}

fn refuses_the_main_thread(voice: &str) {
    let result = AppleVoices.synthesize(
        &request("Um.", voice, Speed::NORMAL),
        &mut Memory::default(),
        &Cancel::new(),
    );
    assert!(matches!(result, Err(SpeechError::Failed { .. })));
}

fn refuses_an_unknown_voice() {
    let voice = "com.apple.voice.premium.pt-BR.Nobody";
    let (result, _) = read_into(
        &request("Um.", voice, Speed::NORMAL),
        Memory::default(),
        &Cancel::new(),
    );
    assert_eq!(
        result,
        Err(SpeechError::UnknownVoice {
            voice: voice.into()
        })
    );
}

/// Each word starts where the sound comes back after a silence, at any speed. This is what proves
/// the unit of the offsets of the system.
fn marks_land_on_the_sound(voice: &str) {
    let text = "Um. Dois. Três. Quatro.";
    for speed in [70, 100, 200, 400].map(Speed) {
        let memory = read(text, voice, speed);
        assert_eq!(spoken(text, &memory), ["Um", "Dois", "Três", "Quatro"]);
        let onsets = onsets(&memory.pcm, memory.rate);
        let off: Vec<u64> = memory
            .words
            .iter()
            .map(|word| {
                let nearest = onsets.iter().map(|o| o.abs_diff(word.samples.start)).min();
                nearest.expect("no sound") * 1_000 / u64::from(memory.rate)
            })
            .collect();
        println!("{speed:?}: words {off:?} ms from their sound");
        assert!(off.iter().filter(|ms| **ms <= 30).count() >= 3, "{off:?}");
    }
}

/// The first loud sample after each 40 ms of silence, in windows of 5 ms.
fn onsets(pcm: &[f32], rate: u32) -> Vec<u64> {
    const LOUD: f32 = 0.005;
    let window = rate as usize / 200;
    let mut found = Vec::new();
    let mut quiet = usize::MAX;
    for (n, chunk) in pcm.chunks(window).enumerate() {
        if let Some(at) = chunk.iter().position(|s| s.abs() > LOUD) {
            if quiet >= 8 {
                found.push((n * window + at) as u64);
            }
            quiet = 0;
        } else {
            quiet = quiet.saturating_add(1);
        }
    }
    found
}

fn accents_and_emoji_keep_their_place(voice: &str) {
    let text = "Olá 😀 mundo, ação é já.";
    let memory = read(text, voice, Speed::NORMAL);
    assert_eq!(
        spoken(text, &memory),
        ["Olá", "😀", "mundo", "ação", "é", "já"]
    );
}

fn text_with_nothing_to_say_ends(voice: &str) {
    for text in ["", " \n ", "..."] {
        let started = Instant::now();
        let memory = read(text, voice, Speed::NORMAL);
        println!(
            "{text:?}: {} samples in {:?}",
            memory.pcm.len(),
            started.elapsed()
        );
        assert!(memory.words.is_empty());
    }
}

fn stops_and_cancels_midway(voice: &str) {
    let request = request(SENTENCE, voice, Speed::NORMAL);
    let whole = read(SENTENCE, voice, Speed::NORMAL).pcm.len();

    let sink = Memory {
        stop_after: Some(whole / 4),
        ..Memory::default()
    };
    let (result, memory) = read_into(&request, sink, &Cancel::new());
    assert_eq!(result, Ok(()));
    assert!(memory.pcm.len() < whole / 2);

    let cancel = Cancel::new();
    let sink = Memory {
        cancel_after: Some((whole / 4, cancel.clone())),
        ..Memory::default()
    };
    let (result, memory) = read_into(&request, sink, &cancel);
    assert_eq!(result, Err(SpeechError::Cancelled));
    assert!(memory.pcm.len() < whole / 2);

    assert_eq!(
        read(SENTENCE, voice, Speed::NORMAL).pcm.len(),
        whole,
        "the read after a cancelled one is whole"
    );
}

fn speeds_come_out(voice: &str) {
    let normal = read(SENTENCE, voice, Speed::NORMAL).pcm.len() as f32;
    let range = speed_range(voice);
    for asked in [
        50, 60, 70, 80, 90, 110, 125, 150, 175, 200, 250, 300, 350, 400, 450,
    ] {
        let got = normal / read(SENTENCE, voice, Speed(asked)).pcm.len() as f32;
        let within = Speed(asked).clamp(*range.start(), *range.end()).factor();
        println!("{voice} at {asked}%: {:.0}%", got * 100.0);
        assert!(
            (got / within - 1.0).abs() < 0.09,
            "{asked}% came out {got}x"
        );
    }
}
