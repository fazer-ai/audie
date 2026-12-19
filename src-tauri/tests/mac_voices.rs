//! The Mac voices read for real: `AVSpeechSynthesizer` hands its audio to
//! the main queue, so this test runs the main run loop (as the app's event
//! loop does) while a worker thread reads, which a cargo unit test cannot.
//!
//! It also settles the unit of the word markers' `byteSampleOffset`: it
//! reads "Um. Dois. Três. Quatro." with the best pt-BR voice, finds where
//! each word's sound starts after a silence and checks that the offsets
//! read with `MARKER_OFFSET_DIVISOR` land there, and the other readings do
//! not. And it reads once as a Mac without the markers does: no word, no
//! error.
//!
//! Set MAC_VOICE_WAV=<path> to keep what it read, MAC_VOICE_TEXT to read
//! another text and MAC_VOICE_LANG (`en-US`, default `pt-BR`) to read it
//! with a voice of another language.

#[cfg(target_os = "macos")]
fn main() {
    let lang: &'static str = match std::env::var("MAC_VOICE_LANG") {
        Ok(lang) => Box::leak(lang.into_boxed_str()),
        Err(_) => "pt-BR",
    };
    let text: &'static str = match std::env::var("MAC_VOICE_TEXT") {
        Ok(text) => Box::leak(text.into_boxed_str()),
        Err(_) => "Olá, tudo bem? Esta é a voz do Mac lendo pelo fazer.ai reader.",
    };
    assert!(
        fazer_ai_reader_lib::mac_voice_probe(lang, text, true).is_err(),
        "a read on the main thread must refuse, not wait on itself"
    );

    let Some(probe) = read(lang, text, true) else {
        return;
    };
    let seconds = probe.samples.len() as f32 / probe.sample_rate as f32;
    let peak = probe.samples.iter().fold(0f32, |m, s| m.max(s.abs()));
    println!(
        "mac_voices: {} read {seconds:.1}s at {} Hz in {} pieces, peak {peak:.2}, {} words ({:?})",
        probe.voice,
        probe.sample_rate,
        probe.pieces,
        probe.words.len(),
        probe.word_timing
    );
    // MAC_VOICE_LANG can be any form the app accepts (`fr-FR`, `en`,
    // `pt_BR`), while the voice id carries the canonical tag.
    assert!(
        probe.voice.starts_with(&format!("apple:{}:", probe.lang)),
        "{} for {lang}",
        probe.voice
    );
    assert!(probe.sample_rate >= 8_000, "{}", probe.sample_rate);
    assert!(seconds > 1.5 && seconds < 120.0, "{seconds}");
    assert!(peak > 0.05, "silent audio (peak {peak})");
    assert!(probe.pieces > 1, "the audio came in one piece");
    check_words(&probe, text);

    if let Ok(path) = std::env::var("MAC_VOICE_WAV") {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: probe.sample_rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut wav = hound::WavWriter::create(&path, spec).unwrap();
        for s in &probe.samples {
            wav.write_sample((s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16)
                .unwrap();
        }
        wav.finalize().unwrap();
        println!("mac_voices: wrote {path}");
    }

    marker_offsets_land_on_the_words();
    without_markers_a_read_has_no_words_and_no_error();
}

#[cfg(not(target_os = "macos"))]
fn main() {}

/// Reads on a worker thread while this one runs the main run loop. None
/// (and a note) when the Mac has no voice of `lang`.
#[cfg(target_os = "macos")]
fn read(
    lang: &'static str,
    text: &'static str,
    markers: bool,
) -> Option<fazer_ai_reader_lib::MacVoiceProbe> {
    use objc2_foundation::{NSDate, NSRunLoop};
    use std::time::{Duration, Instant};

    let worker =
        std::thread::spawn(move || fazer_ai_reader_lib::mac_voice_probe(lang, text, markers));
    let deadline = Instant::now() + Duration::from_secs(60);
    while !worker.is_finished() {
        assert!(Instant::now() < deadline, "the Mac voice did not finish");
        NSRunLoop::mainRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(0.02));
    }
    match worker.join().expect("the read panicked") {
        Ok(probe) => Some(probe),
        Err(e) if e.contains("no Mac voice") => {
            println!("mac_voices: skipped, no {lang} voice on this Mac");
            None
        }
        Err(e) => panic!("the Mac voice failed: {e}"),
    }
}

/// The engine contract: words inside the text, in order of text and of
/// time, inside the audio, at the read's rate, with no end.
#[cfg(target_os = "macos")]
fn check_words(probe: &fazer_ai_reader_lib::MacVoiceProbe, text: &str) {
    let mut previous: Option<(usize, u64)> = None;
    for word in &probe.words {
        assert!(word.text.end <= text.len() && word.text.start < word.text.end);
        assert!(text.is_char_boundary(word.text.start) && text.is_char_boundary(word.text.end));
        assert!(word.start <= probe.samples.len() as u64, "{word:?}");
        assert_eq!(word.sample_rate, probe.sample_rate);
        assert_eq!(word.end, None);
        if let Some((byte, sample)) = previous {
            assert!(word.text.start > byte && word.start >= sample, "{word:?}");
        }
        previous = Some((word.text.start, word.start));
    }
}

/// Where sound starts after at least 80 ms of silence: the first sample
/// above 0.005, found in 10 ms windows.
#[cfg(target_os = "macos")]
fn onsets(samples: &[f32], rate: u32) -> Vec<u64> {
    const LOUD: f32 = 0.005;
    let window = (rate / 100) as usize;
    let mut found = Vec::new();
    let mut quiet = usize::MAX;
    for (n, chunk) in samples.chunks(window).enumerate() {
        match chunk.iter().position(|s| s.abs() > LOUD) {
            Some(at) => {
                if quiet >= 8 {
                    found.push((n * window + at) as u64);
                }
                quiet = 0;
            }
            None => quiet = quiet.saturating_add(1),
        }
    }
    found
}

/// The unit of `byteSampleOffset`, settled on this Mac (spec 5.4): each
/// reading of the offsets (as samples, as bytes over 4 for float32, as
/// bytes over 2 for int16) is matched against the sound onsets, and only
/// the one the engine uses hits at least 3 of the 4 words within 30 ms.
#[cfg(target_os = "macos")]
fn marker_offsets_land_on_the_words() {
    let text = "Um. Dois. Três. Quatro.";
    let Some(probe) = read("pt-BR", text, true) else {
        return;
    };
    if format!("{:?}", probe.word_timing) == "None" {
        println!("mac_voices: no word markers on this Mac, the unit is not checked");
        return;
    }
    assert!(
        !probe.words.is_empty(),
        "the engine says it has word timings, but no word came"
    );
    check_words(&probe, text);
    let words: Vec<&str> = probe.words.iter().map(|w| &text[w.text.clone()]).collect();
    assert_eq!(words, ["Um", "Dois", "Três", "Quatro"]);

    let rate = probe.sample_rate;
    let onsets = onsets(&probe.samples, rate);
    let tolerance = u64::from(rate) * 30 / 1000;
    // The engine divided the raw offset by the constant: multiplying back
    // gives the offset the synthesizer sent (they are whole samples).
    let raw: Vec<u64> = probe
        .words
        .iter()
        .map(|w| w.start * probe.marker_offset_divisor)
        .collect();
    // Words and onsets are both in time order: each word may take a
    // later onset than the one the previous word took, never the same.
    let hits = |divisor: u64| {
        let mut next = 0;
        let mut count = 0;
        for offset in &raw {
            let at = *offset / divisor;
            if let Some(i) = onsets[next..]
                .iter()
                .position(|o| o.abs_diff(at) <= tolerance)
            {
                next += i + 1;
                count += 1;
            }
        }
        count
    };
    let readings: Vec<(u64, usize)> = [1, 2, 4].iter().map(|d| (*d, hits(*d))).collect();
    println!(
        "mac_voices: {} onsets {onsets:?}, marker starts {:?}, hits per divisor {readings:?}",
        probe.voice,
        probe.words.iter().map(|w| w.start).collect::<Vec<_>>()
    );
    let fitting: Vec<u64> = readings
        .iter()
        .filter(|(_, n)| *n >= 3)
        .map(|(d, _)| *d)
        .collect();
    assert_eq!(
        fitting,
        [probe.marker_offset_divisor],
        "only MARKER_OFFSET_DIVISOR places the words on their sound"
    );
}

/// A Mac without the marker callback (or a read that does not ask for
/// it) reads as before: the audio, no word, no error.
#[cfg(target_os = "macos")]
fn without_markers_a_read_has_no_words_and_no_error() {
    let Some(probe) = read("pt-BR", "Um. Dois.", false) else {
        return;
    };
    assert!(probe.words.is_empty(), "{:?}", probe.words);
    assert_eq!(
        format!("{:?}", probe.word_timing),
        "None",
        "an engine without markers says it has no timings"
    );
    assert!(probe.samples.len() as u32 > probe.sample_rate / 2);
}
