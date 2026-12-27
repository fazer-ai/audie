//! Chunks whose words are timed by an estimate.

use super::*;

#[test]
fn the_estimate_is_monotonic_and_covers_the_audible_stretch() {
    let display = "Olá, tudo bem? Esta é a voz que lê o texto inteiro, devagar.";
    let f = Fixture::new(
        plan(
            display,
            &[
                "Olá, tudo bem?",
                "Esta é a voz que lê o texto inteiro, devagar.",
            ],
        ),
        vec![as_written(display, Lang::PtBr, 0)],
    );
    let rate = 24000;
    let mut audio = vec![0.0f32; 6000];
    audio.extend(std::iter::repeat_n(0.2f32, 60_000));
    audio.extend(vec![0.0f32; 9000]);
    let mut b = f.builder(rate);
    b.on_audio_len(audio.len() as u64, rate);
    let t = b.finish(Some(&audio));
    assert_well_formed(&t);
    assert_eq!(t.words.len(), 13);
    assert_eq!(t.words.first().unwrap().start, 6000);
    assert_eq!(t.words.last().unwrap().end, Some(66_000));
    assert_eq!(t.sentences.len(), 2);
    assert_eq!(t.sentences[0].start, 6000);
    assert_eq!(t.sentences[1].end, Some(66_000));
    // The question mark is a longer pause than the comma.
    let gap = |i: usize| t.words[i + 1].start - t.words[i].end.unwrap();
    assert!(gap(2) > gap(0), "{} {}", gap(2), gap(0));
    assert_eq!(gap(3), 0);
}

#[test]
fn a_part_without_engine_words_makes_the_chunk_estimated() {
    let display = "Hello mundo.";
    let f = Fixture::new(
        plan(display, &[display]),
        vec![
            as_written("Hello ", Lang::EnUs, 0),
            as_written("mundo.", Lang::PtBr, 6),
        ],
    );
    let mut b = f.builder(24_000);
    b.on_part(0, 0..1, 0, 24_000);
    b.on_word(EngineWord {
        text: 0..5,
        start: 3000,
        end: Some(8000),
        sample_rate: 24_000,
    });
    b.on_audio_len(12_000, 24_000);
    b.on_part(1, 1..2, 12_000, 22_050);
    b.on_audio_len(11_025, 22_050);
    let t = b.finish(None);
    assert_well_formed(&t);
    assert_eq!(f.texts(&t.words), ["Hello", "mundo"]);
    assert!(t.words.iter().all(|w| w.source == TimingSource::Estimated));
    assert_eq!(t.end, Some(24_000));
}

#[test]
fn english_maps_to_blocks_at_the_estimate_level() {
    let display = "In 2026, Dr. Smith paid $3.50.";
    // As written: espeak expands the forms, the tokens keep them whole.
    let f = Fixture::new(
        plan(display, &[display]),
        vec![as_written(display, Lang::EnUs, 0)],
    );
    let t = f.builder(24_000).finish(Some(&vec![0.1; 48_000]));
    assert_well_formed(&t);
    assert_eq!(
        f.texts(&t.words),
        ["In", "2026", "Dr.", "Smith", "paid", "$3.50"]
    );
    // Spelled out before the engine: the spoken words map back to the same
    // blocks.
    let f = Fixture::new(
        plan(display, &[display]),
        vec![expanded(
            display,
            Lang::EnUs,
            0,
            &[
                ("2026", "twenty twenty-six"),
                ("Dr.", "Doctor"),
                ("$3.50", "three dollars fifty"),
            ],
        )],
    );
    let t = f.builder(24_000).finish(Some(&vec![0.1; 48_000]));
    assert_well_formed(&t);
    assert_eq!(
        f.texts(&t.words),
        ["In", "2026", "Dr.", "Smith", "paid", "$3.50"]
    );
}

#[test]
fn the_final_estimate_puts_a_comma_pause_on_the_silence() {
    let display = "Um, dois três.";
    let f = Fixture::new(
        plan(display, &[display]),
        vec![as_written(display, Lang::PtBr, 0)],
    );
    let mut b = f.builder(24_000);
    b.on_audio_len(24_000, 24_000);
    // A second of voice with a silence from 250 to 400 ms, where the
    // weights put the comma's pause.
    let mut samples = vec![0.2f32; 24_000];
    samples[6000..9600].fill(0.0);
    let t = b.finish(Some(&samples));
    assert_well_formed(&t);
    assert_eq!(f.texts(&t.words), ["Um", "dois", "três"]);
    assert_eq!(t.words[0].end, Some(6000));
    assert_eq!(t.words[1].start, 9600);
    assert_eq!(t.words[2].end, Some(24_000));
}

#[test]
fn a_silent_chunk_keeps_the_plain_estimate() {
    let display = "Um, dois.";
    let f = Fixture::new(
        plan(display, &[display]),
        vec![as_written(display, Lang::PtBr, 0)],
    );
    let mut b = f.builder(24_000);
    b.on_audio_len(12_000, 24_000);
    let t = b.finish(Some(&[0.0f32; 12_000]));
    assert_well_formed(&t);
    let words = estimate::spoken_words(display, Lang::PtBr);
    let weights: Vec<(f32, f32)> = words.iter().map(|w| (w.weight, w.pause_after)).collect();
    let plain = estimate::distribute(&weights, 0..12_000);
    assert_eq!(
        times(&t.words),
        plain
            .iter()
            .map(|r| (r.start, Some(r.end)))
            .collect::<Vec<_>>()
    );
}

#[test]
fn while_streaming_the_estimate_follows_the_read_pace() {
    let display = "Um dois três quatro cinco seis sete oito nove.";
    let f = Fixture::new(
        plan(display, &[display]),
        vec![as_written(display, Lang::PtBr, 0)],
    );
    let mut b = f.builder(24_000);
    b.on_audio_len(2400, 24_000);
    let first = b.snapshot();
    // The text's weight at the initial pace, longer than the audio so far.
    let words = estimate::spoken_words(display, Lang::PtBr);
    let weights: Vec<(f32, f32)> = words.iter().map(|w| (w.weight, w.pause_after)).collect();
    let expected = ReadPace::new(1.0, 24_000).expected_samples(estimate::total_weight(&weights));
    assert!(expected > 2400);
    assert_eq!(first.words.last().unwrap().end, Some(expected));
    assert_eq!(first.end, None);
    assert_eq!(first.revision, 0);
    b.on_audio_len(45_600, 24_000);
    let last = b.finish(None);
    assert_eq!(last.revision, 1);
    assert_eq!(last.words.last().unwrap().end, Some(48_000));
    // The next chunk of the read starts from the pace learned here.
    let mut next = f.builder(24_000).with_pace(b.pace());
    let t = next.snapshot();
    assert_eq!(t.words.last().unwrap().end, Some(48_000));
}
