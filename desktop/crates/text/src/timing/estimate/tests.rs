use std::ops::Range;

use audie_timeline::EngineWord;

use super::pace::INITIAL_WEIGHT_PER_SECOND;
use super::weights::*;
use super::*;
use crate::language::Lang;

fn words(text: &str, lang: Lang) -> Vec<&str> {
    spoken_words(text, lang)
        .into_iter()
        .map(|w| &text[w.range])
        .collect()
}

#[test]
fn weights_in_portuguese() {
    let pt = Lang::PtBr;
    assert_eq!(syllables("casa", pt), 2.0);
    assert_eq!(syllables("pão", pt), 1.0);
    assert_eq!(syllables("Maracanã", pt), 4.0);
    assert_eq!(syllables("três", pt), 1.0);
    assert_eq!(syllables("e", pt), 1.0);
    // An acronym in capitals is read letter by letter.
    assert_eq!(syllables("IBGE", pt), 4.0);
    // Digits that reach the engine.
    assert_eq!(syllables("2026", pt), 6.0);
    assert_eq!(syllables("14h30", pt), 1.0 + 4.0 * DIGIT_WEIGHT);
    // Spanish, Italian and French count the same way, `y` included.
    assert_eq!(syllables("muy", Lang::Es), 1.0);
    assert_eq!(syllables("ciao", Lang::It), 1.0);
}

#[test]
fn weights_in_english() {
    let en = Lang::EnUs;
    assert_eq!(syllables("make", en), 1.0);
    assert_eq!(syllables("sure", en), 1.0);
    assert_eq!(syllables("the", en), 1.0);
    assert_eq!(syllables("table", en), 2.0);
    assert_eq!(syllables("free", en), 1.0);
    assert_eq!(syllables("learning", en), 2.0);
    assert_eq!(syllables("feature", en), 2.0);
    // Portuguese keeps the final e.
    assert_eq!(syllables("make", Lang::PtBr), 2.0);
}

#[test]
fn word_weight_adds_letters_and_symbols_read_aloud() {
    let en = Lang::EnUs;
    // Syllables plus each Latin letter.
    assert_eq!(word_weight("the", en), 1.0 + 3.0 * LETTER_WEIGHT);
    assert_eq!(
        word_weight("strength", en),
        1.0 + 8.0 * LETTER_WEIGHT,
        "consonants make a one-syllable word longer"
    );
    // A dot or slash inside a word is read aloud, one at the edge is not.
    let dotted = word_weight("fazer.ai", en);
    assert_eq!(
        dotted,
        syllables("fazer.ai", en) + 7.0 * LETTER_WEIGHT + INNER_SYMBOL_WEIGHT
    );
    assert_eq!(inner_symbols("GPU/CPU"), 1);
    assert_eq!(inner_symbols("Dr."), 0);
    assert_eq!(inner_symbols("http://127.0.0.1:8765/v1"), 8);
    // Ideograms and Devanagari syllables have no letters: each weighs
    // about what a Latin syllable with its letters does.
    assert_eq!(word_weight("今", Lang::Ja), NON_LATIN_SYLLABLE_WEIGHT);
    assert!((word_weight("नमस्ते", Lang::Hi) - 3.0 * NON_LATIN_SYLLABLE_WEIGHT).abs() < 1e-5);
    // A word with nothing to say weighs nothing.
    assert_eq!(word_weight("—", Lang::PtBr), 0.0);
}

#[test]
fn silences_are_the_quiet_stretches_inside_the_span() {
    let rate = 24_000;
    let ms = |n: usize| n * 24;
    let mut audio = vec![0.2f32; ms(300)];
    // 150 ms of silence, then 50 ms (too short), then voice again.
    audio[ms(100)..ms(250)].fill(0.0);
    audio.extend(vec![0.2f32; ms(100)]);
    audio[ms(320)..ms(370)].fill(0.0);
    let found = silences(&audio, rate, 0..audio.len());
    assert_eq!(found, vec![ms(100)..ms(250)]);
    // Outside the span nothing counts.
    assert!(silences(&audio, rate, ms(260)..audio.len()).is_empty());
    // Measured in samples: exactly 120 ms off any 1 ms boundary counts,
    // one sample less does not.
    let mut odd = vec![0.2f32; 10_000];
    odd[1001..1001 + 2880].fill(0.0);
    assert_eq!(silences(&odd, rate, 0..odd.len()), vec![1001..3881]);
    odd[1001] = 0.2;
    assert!(silences(&odd, rate, 0..odd.len()).is_empty());
}

#[test]
fn fitted_pauses_land_on_the_nearest_silence() {
    // Three words, a comma after the first: by weight the pause is
    // centred at 2 of 7, the silence a bit later.
    let weights = [(1.0, 2.0), (2.0, 0.0), (2.0, 0.0)];
    let span = 0..7000;
    let plain = distribute(&weights, span.clone());
    assert_eq!(plain[1].start, 3000);
    let fitted = distribute_fitted(
        &weights,
        span.clone(),
        std::slice::from_ref(&(2300..3400)),
        1000,
    );
    // The first word fills the stretch before the silence, the others
    // share the one after it.
    assert_eq!(fitted[0], 0..2300);
    assert_eq!(fitted[1], 3400..5200);
    assert_eq!(fitted[2], 5200..7000);
    // Too far away: the plain estimate stays.
    assert_eq!(
        distribute_fitted(
            &weights,
            span.clone(),
            std::slice::from_ref(&(6000..6500)),
            1000
        ),
        plain
    );
    // Two commas near one silence: the closer one takes it.
    let three = [(1.0, 1.0), (1.0, 1.0), (1.0, 0.0)];
    // Centres at 1.5 and 3.5 of 5, over 900: 270 and 630.
    let fitted = distribute_fitted(&three, 0..900, std::slice::from_ref(&(550..674)), 400);
    assert_eq!(fitted[0], 0..183);
    assert_eq!(fitted[1].end, 550);
    assert_eq!(fitted[2], 674..900);
    // No pause, nothing to fit.
    let flat = [(1.0, 0.0), (1.0, 0.0)];
    assert_eq!(
        distribute_fitted(&flat, 0..1000, std::slice::from_ref(&(400..600)), 1000),
        distribute(&flat, 0..1000)
    );
}

#[test]
fn weights_in_cjk_and_hindi() {
    assert_eq!(
        words("今日は晴れ", Lang::Ja),
        ["今", "日", "は", "晴", "れ"]
    );
    assert_eq!(syllables("今", Lang::Ja), 1.0);
    assert_eq!(syllables("नमस्ते", Lang::Hi), 3.0);
}

#[test]
fn pauses_follow_punctuation() {
    let text = "Um, dois; três. Quatro… cinco (seis) sete";
    let ws = spoken_words(text, Lang::PtBr);
    let pauses: Vec<f32> = ws.iter().map(|w| w.pause_after).collect();
    assert_eq!(
        pauses,
        [
            PAUSE_COMMA,
            PAUSE_CLAUSE,
            PAUSE_SENTENCE,
            PAUSE_ELLIPSIS,
            PAUSE_PARENTHESIS,
            PAUSE_PARENTHESIS,
            0.0
        ]
    );
}

#[test]
fn tokens_keep_symbols_and_abbreviations() {
    assert_eq!(
        words("In 2026, Dr. Smith paid $3.50.", Lang::EnUs),
        ["In", "2026", "Dr.", "Smith", "paid", "$3.50"]
    );
    let ws = spoken_words("O Dr. Silva chegou.", Lang::PtBr);
    assert_eq!(ws[1].pause_after, 0.0);
    assert_eq!(words("J. R. Tolkien", Lang::EnUs), ["J.", "R.", "Tolkien"]);
    assert_eq!(words("— «olá» —", Lang::PtBr), ["olá"]);
    // A decomposed accent stays with its letter.
    assert_eq!(
        words("um cafe\u{301}, por favor", Lang::PtBr),
        ["um", "cafe\u{301}", "por", "favor"]
    );
}

#[test]
fn useful_range_skips_silence_and_clicks() {
    let rate = 24000;
    let mut audio = vec![0.0f32; 7200];
    // A click shorter than the sustain is not voice.
    audio[1000] = 0.5;
    audio.extend(std::iter::repeat_n(0.05, 4800));
    audio.extend(vec![0.0; 7200]);
    let range = useful_range(&audio, rate).unwrap();
    assert_eq!(range, 7200..12000);
    assert_eq!(useful_range(&[0.0; 4800], rate), None);
    // A wave that crosses zero is still voice.
    let wave: Vec<f32> = (0..4800).map(|i| (i as f32 * 0.3).sin() * 0.2).collect();
    let r = useful_range(&wave, rate).unwrap();
    assert!(r.start < 10 && r.end > 4790, "{r:?}");
}

#[test]
fn distribution_is_monotonic_and_covers_the_span() {
    let weights = [(2.0, 1.0), (1.0, 0.0), (3.0, 2.0), (1.0, 2.5)];
    let out = distribute(&weights, 1000..9000);
    assert_eq!(out.first().unwrap().start, 1000);
    assert_eq!(out.last().unwrap().end, 9000);
    for pair in out.windows(2) {
        assert!(pair[0].start <= pair[0].end);
        assert!(pair[0].end <= pair[1].start);
    }
    // Weight 2 of a total of 10 (the last pause does not count).
    assert_eq!(out[0], 1000..2600);
    assert_eq!(out[1].start, 3400);
}

#[test]
fn pace_starts_from_the_spec_rate_and_learns() {
    let mut pace = ReadPace::new(1.0, 24000);
    let second = INITIAL_WEIGHT_PER_SECOND;
    assert_eq!(pace.expected_samples(second), 24000);
    let fast = ReadPace::new(2.0, 24000);
    assert_eq!(fast.expected_samples(second), 12000);
    pace.observe(6.0, 24000);
    assert_eq!(pace.expected_samples(6.0), 24000);
    pace.observe(0.0, 1000);
    assert_eq!(pace.expected_samples(6.0), 24000);
}

/// For each word the engine reported, how far (in ms) the estimate puts
/// the start of the spoken word it falls on.
fn start_errors_ms(
    spoken: &str,
    lang: Lang,
    audio: &[f32],
    rate: u32,
    engine_words: &[EngineWord],
) -> Vec<f64> {
    let words = spoken_words(spoken, lang);
    let audible = useful_range(audio, rate);
    let span = audible.clone().unwrap_or(0..audio.len());
    let weights: Vec<(f32, f32)> = words.iter().map(|w| (w.weight, w.pause_after)).collect();
    // The same path as the timeline builder's final estimate.
    let quiet: Vec<Range<u64>> = if audible.is_some() {
        silences(audio, rate, span.clone())
            .into_iter()
            .map(|r| r.start as u64..r.end as u64)
            .collect()
    } else {
        Vec::new()
    };
    let times = distribute_fitted(
        &weights,
        span.start as u64..span.end as u64,
        &quiet,
        max_shift(rate),
    );
    engine_words
        .iter()
        .filter_map(|ew| {
            let i = words.iter().position(|w| {
                w.range.start < ew.text.end.max(ew.text.start + 1) && ew.text.start < w.range.end
            })?;
            let engine_start = ew.start as f64 * rate as f64 / ew.sample_rate as f64;
            let diff = (times[i].start as f64 - engine_start).abs();
            Some(diff * 1000.0 / rate as f64)
        })
        .collect()
}

#[test]
fn calibration_measures_the_start_error_per_engine_word() {
    // "Um dois" over a second of voice: the estimate starts "dois" at
    // the weight of "Um" over the total. The engine says 0.6 s (at
    // 48 kHz).
    let audio = vec![0.1f32; 24_000];
    let words = [
        EngineWord {
            text: 0..2,
            start: 0,
            end: None,
            sample_rate: 48_000,
        },
        EngineWord {
            text: 3..7,
            start: 28_800,
            end: None,
            sample_rate: 48_000,
        },
    ];
    let errors = start_errors_ms("Um dois", Lang::PtBr, &audio, 24_000, &words);
    assert_eq!(errors.len(), 2);
    assert!(errors[0].abs() < 0.1, "{errors:?}");
    let (um, dois) = (
        word_weight("Um", Lang::PtBr),
        word_weight("dois", Lang::PtBr),
    );
    let estimated_ms = 1000.0 * um as f64 / (um + dois) as f64;
    assert!(
        (errors[1] - (600.0 - estimated_ms)).abs() < 0.1,
        "{errors:?}"
    );
}
