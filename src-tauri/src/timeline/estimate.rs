//! Estimated word timings, for engines that do not report them.
//!
//! Each spoken word weighs its estimated syllables, its letters and the
//! symbols read aloud inside it, each punctuation mark a pause, and the
//! chunk's audible stretch is shared out by weight. Once the audio is known,
//! each pause moves onto the nearest silence. The constants are calibrated
//! against Kokoro's own durations (see the `calibration` test at the end,
//! which needs the model on disk).

use std::ops::Range;

use crate::language::Lang;

/// Weight of each digit that reaches the engine as a digit (no normalizer
/// spelled it out).
pub const DIGIT_WEIGHT: f32 = 1.5;
/// Weight of each letter of an acronym in capitals (read letter by letter).
pub const ACRONYM_LETTER_WEIGHT: f32 = 1.0;
/// Pauses after a word, in units of word weight.
pub const PAUSE_COMMA: f32 = 2.0;
pub const PAUSE_CLAUSE: f32 = 2.5;
pub const PAUSE_SENTENCE: f32 = 4.5;
pub const PAUSE_ELLIPSIS: f32 = 5.0;
pub const PAUSE_PARAGRAPH: f32 = 5.0;
pub const PAUSE_PARENTHESIS: f32 = 0.5;
/// Amplitude above which a sample counts as voice.
pub const VOICE_THRESHOLD: f32 = 0.01;
/// How long the voice must last to start or end the audible stretch.
pub const VOICE_SUSTAIN_MS: u32 = 10;
/// Speaking rate a read starts from, in weight per second at speed 1. It
/// keeps the ratio the spec's 4.5 syllables per second had to Kokoro's
/// measured rate before letters and symbols weighed in (Kokoro now
/// measures about 10 per second, it measured about 5.7 then).
pub const INITIAL_WEIGHT_PER_SECOND: f64 = 8.0;
/// Weight of each Latin letter on top of the syllables: a word with more
/// consonants around its vowels takes longer to say.
pub const LETTER_WEIGHT: f32 = 0.3;
/// Weight of each `.`, `/`, `:`, `@` or `_` inside a word, which the engine
/// reads aloud ("fazer.ai", "GPU/CPU", an address).
pub const INNER_SYMBOL_WEIGHT: f32 = 3.0;
/// Weight of an ideogram, a kana or a Devanagari syllable, which have no
/// letters to add: a Latin syllable with its letters weighs about this
/// much, so these scripts keep the starting pace the spec gave them.
pub const NON_LATIN_SYLLABLE_WEIGHT: f32 = 1.8;
/// Whether the final estimate moves the punctuation pauses onto the silences
/// of the audio.
pub const FIT_PAUSES_TO_SILENCES: bool = true;
/// Shortest silence inside the audible stretch a pause can land on.
pub const SILENCE_MIN_MS: u32 = 120;
/// How far from where the weights put it a pause may move to a silence.
pub const SILENCE_MAX_SHIFT_MS: u32 = 400;

/// A word of the spoken text with its weight.
#[derive(Debug, Clone, PartialEq)]
pub struct SpokenWord {
    /// Bytes in the spoken text.
    pub range: Range<usize>,
    /// Estimated syllables.
    pub weight: f32,
    /// Pause after the word, in syllables.
    pub pause_after: f32,
}

/// Abbreviations whose final period belongs to the word and is not a
/// pause ("Dr. Silva"). Compared lowercased, without the period.
const ABBREVIATIONS: &[&str] = &[
    "dr", "dra", "drs", "sr", "sra", "srs", "srta", "mr", "mrs", "ms", "prof", "profa", "st", "jr",
    "etc", "vs", "ex", "av", "pág", "pag", "cia", "ltda", "inc", "co", "sto", "sta", "eng", "exmo",
    "exma", "ilmo", "gen", "gov", "rep", "sen", "dep", "vol", "cap", "art", "fig", "obs", "aprox",
    "tel", "nº", "núm", "e.g", "i.e", "sres", "sras", "mme", "mlle", "dott", "approx", "dept",
];

/// Ideograms and kana: one syllable (and one word) per character.
fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x3040..=0x30FF   // hiragana, katakana
        | 0x31F0..=0x31FF // katakana extensions
        | 0x3400..=0x4DBF // CJK extension A
        | 0x4E00..=0x9FFF // CJK unified ideographs
        | 0xF900..=0xFAFF // compatibility ideographs
        | 0xFF66..=0xFF9F // half-width katakana
        | 0x20000..=0x2FFFF)
}

fn is_vowel(c: char) -> bool {
    matches!(
        c.to_lowercase().next().unwrap_or(c),
        'a' | 'e'
            | 'i'
            | 'o'
            | 'u'
            | 'y'
            | 'á'
            | 'à'
            | 'â'
            | 'ã'
            | 'ä'
            | 'é'
            | 'è'
            | 'ê'
            | 'ë'
            | 'í'
            | 'ì'
            | 'î'
            | 'ï'
            | 'ó'
            | 'ò'
            | 'ô'
            | 'õ'
            | 'ö'
            | 'ú'
            | 'ù'
            | 'û'
            | 'ü'
            | 'ý'
            | 'ÿ'
            | 'æ'
            | 'œ'
    )
}

fn vowel_groups(letters: &str) -> usize {
    let mut groups = 0;
    let mut in_vowel = false;
    for c in letters.chars() {
        let v = is_vowel(c);
        if v && !in_vowel {
            groups += 1;
        }
        in_vowel = v;
    }
    groups
}

/// Devanagari syllables: each independent vowel or consonant starts one,
/// except a consonant the virama joins to the next.
fn devanagari_syllables(word: &str) -> usize {
    const VIRAMA: char = '\u{094D}';
    let chars: Vec<char> = word.chars().collect();
    chars
        .iter()
        .enumerate()
        .filter(|&(i, &c)| {
            let u = c as u32;
            (0x0904..=0x0939).contains(&u) && chars.get(i + 1) != Some(&VIRAMA)
                || matches!(u, 0x0958..=0x0961)
        })
        .count()
}

fn is_english(lang: Lang) -> bool {
    matches!(lang, Lang::EnUs | Lang::EnGb)
}

/// Estimated syllables of one spoken word in `lang`.
pub fn syllables(word: &str, lang: Lang) -> f32 {
    let cjk = word.chars().filter(|c| is_cjk(*c)).count();
    let digits = word.chars().filter(|c| c.is_ascii_digit()).count();
    let deva = devanagari_syllables(word);
    let letters: String = word
        .chars()
        .filter(|c| c.is_alphabetic() && !is_cjk(*c) && !(0x0900..=0x097F).contains(&(*c as u32)))
        .collect();
    let letter_count = letters.chars().count();
    let acronym = letter_count >= 2
        && letters.chars().all(|c| c.is_uppercase())
        && word.chars().filter(|c| c.is_alphabetic()).count() == letter_count;
    let latin = if letter_count == 0 {
        0.0
    } else if acronym {
        letter_count as f32 * ACRONYM_LETTER_WEIGHT
    } else {
        let mut groups = vowel_groups(&letters);
        if is_english(lang) && groups > 1 {
            let lower = letters.to_lowercase();
            let silent_e = lower.ends_with('e')
                && !lower.ends_with("ee")
                && !(lower.ends_with("le")
                    && lower.chars().rev().nth(2).is_some_and(|c| !is_vowel(c)));
            if silent_e {
                groups -= 1;
            }
        }
        groups.max(1) as f32
    };
    let weight = latin + cjk as f32 + deva as f32 + digits as f32 * DIGIT_WEIGHT;
    if weight > 0.0 {
        weight
    } else if word.chars().any(char::is_alphanumeric) {
        1.0
    } else {
        0.0
    }
}

/// The weight of one spoken word: its syllables, its letters and the
/// symbols inside it that are read aloud.
pub fn word_weight(word: &str, lang: Lang) -> f32 {
    let syllables = syllables(word, lang);
    if syllables <= 0.0 {
        return 0.0;
    }
    let latin_letters = word
        .chars()
        .filter(|c| c.is_alphabetic() && !is_cjk(*c) && !(0x0900..=0x097F).contains(&(*c as u32)))
        .count();
    let non_latin = word.chars().filter(|c| is_cjk(*c)).count() + devanagari_syllables(word);
    syllables
        + latin_letters as f32 * LETTER_WEIGHT
        + non_latin as f32 * (NON_LATIN_SYLLABLE_WEIGHT - 1.0)
        + inner_symbols(word) as f32 * INNER_SYMBOL_WEIGHT
}

/// The `.`, `/`, `:`, `@` and `_` between the first and last character of
/// a word, after its sentence punctuation is set aside ("Dr." has none).
fn inner_symbols(word: &str) -> usize {
    let core = word.trim_matches(|c| matches!(c, '.' | ',' | ';' | ':' | '!' | '?'));
    let chars: Vec<char> = core.chars().collect();
    chars
        .iter()
        .enumerate()
        .filter(|&(i, c)| matches!(c, '.' | '/' | ':' | '@' | '_') && i > 0 && i + 1 < chars.len())
        .count()
}

/// The pause punctuation between two words implies.
fn pause_of(gap: &str) -> f32 {
    let mut pause: f32 = 0.0;
    if gap.contains('…') || gap.contains("...") {
        pause = pause.max(PAUSE_ELLIPSIS);
    }
    for c in gap.chars() {
        let p = match c {
            '.' | '!' | '?' | '。' | '！' | '？' | '।' => PAUSE_SENTENCE,
            ';' | ':' | '；' | '：' => PAUSE_CLAUSE,
            ',' | '，' | '、' => PAUSE_COMMA,
            '(' | ')' | '（' | '）' => PAUSE_PARENTHESIS,
            '\n' => PAUSE_PARAGRAPH,
            _ => 0.0,
        };
        pause = pause.max(p);
    }
    pause
}

/// Characters stripped from the edges of a word (its punctuation).
fn is_edge_punct(c: char) -> bool {
    !c.is_alphanumeric()
        && !is_combining_mark(c)
        && !matches!(c, '$' | '€' | '£' | '¥' | '%' | '&' | '@' | '#' | '+')
}

/// A combining mark belongs to the letter before it (a decomposed accent).
fn is_combining_mark(c: char) -> bool {
    matches!(c as u32,
        0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F)
}

/// The words of a spoken text, each with its weight and the pause after it.
/// Ideograms and kana are a word each. A trailing period stays in the word
/// when the word is an abbreviation, and is then not a pause.
pub fn spoken_words(text: &str, lang: Lang) -> Vec<SpokenWord> {
    let mut ranges: Vec<Range<usize>> = Vec::new();
    let mut start: Option<usize> = None;
    let push = |ranges: &mut Vec<Range<usize>>, r: Range<usize>| {
        // Trim punctuation at the edges.
        let s = &text[r.clone()];
        let lead = s.len() - s.trim_start_matches(is_edge_punct).len();
        let trimmed = s.trim_end_matches(is_edge_punct);
        if lead >= trimmed.len() {
            return;
        }
        let mut end = r.start + trimmed.len();
        let core = &text[r.start + lead..end];
        let after = &text[end..r.end];
        if after.starts_with('.') && !after.starts_with("...") {
            let lower = core.to_lowercase();
            let single_capital = core.chars().count() == 1 && core.chars().all(char::is_uppercase);
            if single_capital || ABBREVIATIONS.contains(&lower.as_str()) {
                end += 1;
            }
        }
        ranges.push(r.start + lead..end);
    };
    for (i, c) in text.char_indices() {
        if c.is_whitespace() {
            if let Some(s) = start.take() {
                push(&mut ranges, s..i);
            }
        } else if is_cjk(c) {
            if let Some(s) = start.take() {
                push(&mut ranges, s..i);
            }
            ranges.push(i..i + c.len_utf8());
        } else if start.is_none() {
            start = Some(i);
        }
    }
    if let Some(s) = start {
        push(&mut ranges, s..text.len());
    }
    let mut words: Vec<SpokenWord> = ranges
        .iter()
        .map(|r| SpokenWord {
            range: r.clone(),
            weight: word_weight(&text[r.clone()], lang),
            pause_after: 0.0,
        })
        .filter(|w| w.weight > 0.0)
        .collect();
    for i in 0..words.len() {
        let gap_end = words.get(i + 1).map_or(text.len(), |w| w.range.start);
        let gap = &text[words[i].range.end..gap_end];
        words[i].pause_after = pause_of(gap);
    }
    words
}

/// The audible stretch of a chunk: from the first to the last run of
/// voice above [`VOICE_THRESHOLD`] that lasts [`VOICE_SUSTAIN_MS`]. None
/// when the audio never holds the voice that long.
pub fn useful_range(samples: &[f32], rate: u32) -> Option<Range<usize>> {
    let block = (rate as usize / 1000).max(1);
    let need = VOICE_SUSTAIN_MS as usize;
    let loud: Vec<bool> = samples
        .chunks(block)
        .map(|b| b.iter().any(|s| s.abs() > VOICE_THRESHOLD))
        .collect();
    let mut first = None;
    let mut run = 0;
    for (i, &l) in loud.iter().enumerate() {
        run = if l { run + 1 } else { 0 };
        if run == need {
            first = Some(i + 1 - need);
            break;
        }
    }
    let first = first?;
    let mut last = first + need;
    run = 0;
    for i in (first..loud.len()).rev() {
        run = if loud[i] { run + 1 } else { 0 };
        if run == need {
            last = i + need;
            break;
        }
    }
    let start = first * block;
    // The exact last sample above the threshold inside the last block.
    let block_end = (last * block).min(samples.len());
    let end = samples[..block_end]
        .iter()
        .rposition(|s| s.abs() > VOICE_THRESHOLD)
        .map_or(block_end, |p| p + 1);
    let start = start
        + samples[start..end]
            .iter()
            .position(|s| s.abs() > VOICE_THRESHOLD)
            .unwrap_or(0);
    Some(start..end)
}

/// The silences of at least [`SILENCE_MIN_MS`] inside `span`: runs of
/// samples none of which passes [`VOICE_THRESHOLD`].
pub fn silences(samples: &[f32], rate: u32, span: Range<usize>) -> Vec<Range<usize>> {
    let need = (SILENCE_MIN_MS as usize * rate as usize / 1000).max(1);
    let end = span.end.min(samples.len());
    let mut out = Vec::new();
    let mut quiet_from: Option<usize> = None;
    let start = span.start.min(end);
    // One more step past the end closes a run that reaches it.
    let quiet_at = samples[start..end]
        .iter()
        .map(|s| s.abs() <= VOICE_THRESHOLD)
        .chain(std::iter::once(false));
    for (i, quiet) in (start..).zip(quiet_at) {
        match (quiet, quiet_from) {
            (true, None) => quiet_from = Some(i),
            (false, Some(from)) => {
                if i - from >= need {
                    out.push(from..i);
                }
                quiet_from = None;
            }
            _ => {}
        }
    }
    out
}

/// Total weight of the words with the pauses between them (not the pause
/// after the last word, which has no audio).
pub fn total_weight(weights: &[(f32, f32)]) -> f64 {
    let n = weights.len();
    weights
        .iter()
        .enumerate()
        .map(|(i, (w, p))| *w as f64 + if i + 1 < n { *p as f64 } else { 0.0 })
        .sum()
}

/// Shares `span` out among words given as `(weight, pause_after)`: each
/// word gets its weight's share, and the pause after it is a gap before
/// the next. The result is monotonic and covers `span` from the first
/// start to the last end.
pub fn distribute(weights: &[(f32, f32)], span: Range<u64>) -> Vec<Range<u64>> {
    let total = total_weight(weights);
    if weights.is_empty() {
        return Vec::new();
    }
    let len = span.end.saturating_sub(span.start) as f64;
    let at = |w: f64| -> u64 {
        if total <= 0.0 {
            span.start
        } else {
            span.start + (len * (w / total)).round() as u64
        }
    };
    let mut out = Vec::with_capacity(weights.len());
    let mut cum = 0.0f64;
    let n = weights.len();
    for (i, (w, p)) in weights.iter().enumerate() {
        let start = at(cum);
        cum += *w as f64;
        let end = if i + 1 == n {
            span.end.max(start)
        } else {
            at(cum)
        };
        out.push(start..end);
        if i + 1 < n {
            cum += *p as f64;
        }
    }
    out
}

/// [`distribute`], with each punctuation pause moved onto the silence of
/// the audio nearest to where the weights put it, within `max_shift`
/// samples. The words between two such silences share the stretch between
/// them. Silences are matched in order, each at most once.
pub fn distribute_fitted(
    weights: &[(f32, f32)],
    span: Range<u64>,
    silences: &[Range<u64>],
    max_shift: u64,
) -> Vec<Range<u64>> {
    let plain = distribute(weights, span.clone());
    let total = total_weight(weights);
    if silences.is_empty() || weights.len() < 2 || total <= 0.0 {
        return plain;
    }
    let scale = span.end.saturating_sub(span.start) as f64 / total;
    // Each pause takes its nearest silence. When two pauses want the same
    // silence, or would cross, the closer one keeps it.
    // (last word before the pause, silence index, distance)
    let mut picks: Vec<(usize, usize, f64)> = Vec::new();
    for (i, (w, p)) in weights.iter().enumerate().take(weights.len() - 1) {
        if *p <= 0.0 {
            continue;
        }
        let centre = plain[i].start as f64 + (*w as f64 + *p as f64 / 2.0) * scale;
        let best = silences
            .iter()
            .enumerate()
            .map(|(j, s)| (j, ((s.start + s.end) as f64 / 2.0 - centre).abs()))
            .filter(|&(_, d)| d <= max_shift as f64)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((j, d)) = best else {
            continue;
        };
        let mut keep = true;
        while let Some(&(_, last_j, last_d)) = picks.last() {
            if last_j < j {
                break;
            }
            if d < last_d {
                picks.pop();
            } else {
                keep = false;
                break;
            }
        }
        if keep {
            picks.push((i, j, d));
        }
    }
    let anchors: Vec<(usize, Range<u64>)> = picks
        .into_iter()
        .map(|(i, j, _)| (i, silences[j].clone()))
        .collect();
    if anchors.is_empty() {
        return plain;
    }
    let mut out = Vec::with_capacity(weights.len());
    let mut first_word = 0;
    let mut from = span.start;
    let last = (weights.len() - 1, span.end..span.end);
    for (i, silence) in anchors.into_iter().chain(std::iter::once(last)) {
        let to = silence.start.max(from);
        out.extend(distribute(&weights[first_word..=i], from..to));
        first_word = i + 1;
        from = silence.end.max(to);
    }
    out
}

/// Speaking rate of a read, learned from its finished chunks: weight (in
/// syllables, with pauses) per sample of the read. Starts at
/// [`INITIAL_WEIGHT_PER_SECOND`] times the speed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReadPace {
    initial: f64,
    weight: f64,
    samples: f64,
}

impl ReadPace {
    pub fn new(speed: f32, read_rate: u32) -> Self {
        let speed = if speed.is_finite() && speed > 0.0 {
            speed as f64
        } else {
            1.0
        };
        Self {
            initial: INITIAL_WEIGHT_PER_SECOND * speed / read_rate.max(1) as f64,
            weight: 0.0,
            samples: 0.0,
        }
    }

    /// Weight per sample of the read.
    pub fn per_sample(&self) -> f64 {
        if self.samples > 0.0 && self.weight > 0.0 {
            self.weight / self.samples
        } else {
            self.initial
        }
    }

    /// Samples `weight` is expected to last.
    pub fn expected_samples(&self, weight: f64) -> u64 {
        (weight / self.per_sample()).round().max(0.0) as u64
    }

    /// Adds a finished chunk: `weight` spoken over `samples`.
    pub fn observe(&mut self, weight: f64, samples: u64) {
        if weight > 0.0 && samples > 0 {
            self.weight += weight;
            self.samples += samples as f64;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        engine_words: &[crate::model_families::EngineWord],
    ) -> Vec<f64> {
        let words = spoken_words(spoken, lang);
        let audible = useful_range(audio, rate);
        let span = audible.clone().unwrap_or(0..audio.len());
        let weights: Vec<(f32, f32)> = words.iter().map(|w| (w.weight, w.pause_after)).collect();
        // The same path as the timeline builder's final estimate.
        let quiet: Vec<Range<u64>> = if FIT_PAUSES_TO_SILENCES && audible.is_some() {
            silences(audio, rate, span.clone())
                .into_iter()
                .map(|r| r.start as u64..r.end as u64)
                .collect()
        } else {
            Vec::new()
        };
        let max_shift = SILENCE_MAX_SHIFT_MS as u64 * rate as u64 / 1000;
        let times = distribute_fitted(
            &weights,
            span.start as u64..span.end as u64,
            &quiet,
            max_shift,
        );
        engine_words
            .iter()
            .filter_map(|ew| {
                let i = words.iter().position(|w| {
                    w.range.start < ew.text.end.max(ew.text.start + 1)
                        && ew.text.start < w.range.end
                })?;
                let engine_start = ew.start as f64 * rate as f64 / ew.sample_rate as f64;
                let diff = (times[i].start as f64 - engine_start).abs();
                Some(diff * 1000.0 / rate as f64)
            })
            .collect()
    }

    #[test]
    fn calibration_measures_the_start_error_per_engine_word() {
        use crate::model_families::EngineWord;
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

    /// The model folder with the name and size of each file in it.
    fn model_fingerprint(dir: &std::path::Path) -> String {
        let mut files: Vec<String> = std::fs::read_dir(dir)
            .map(|entries| {
                entries
                    .flatten()
                    .map(|e| {
                        // Through a symlink to the file it points to.
                        let size = std::fs::metadata(e.path()).map_or(0, |m| m.len());
                        format!("{}:{size}", e.file_name().to_string_lossy())
                    })
                    .collect()
            })
            .unwrap_or_default();
        files.sort();
        let dir = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
        format!("{} {}", dir.display(), files.join(","))
    }

    fn read_cached(
        base: &std::path::Path,
        source: &str,
        spoken: &str,
    ) -> Option<(Vec<f32>, u32, Vec<crate::model_families::EngineWord>)> {
        let meta = std::fs::read_to_string(base.with_extension("txt")).ok()?;
        let mut lines = meta.lines();
        if lines.next()? != source || lines.next()? != spoken {
            return None;
        }
        // A damaged or incomplete entry is a miss.
        let (rate, len) = lines.next()?.split_once(' ')?;
        let (rate, len): (u32, usize) = (rate.parse().ok()?, len.parse().ok()?);
        let words = lines
            .map(|l| {
                let f: Vec<&str> = l.split(' ').collect();
                let field = |i: usize| f.get(i).and_then(|v| v.parse::<u64>().ok());
                Some(crate::model_families::EngineWord {
                    text: field(0)? as usize..field(1)? as usize,
                    start: field(2)?,
                    end: field(3),
                    sample_rate: field(4)? as u32,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let bytes = std::fs::read(base.with_extension("f32")).ok()?;
        let (chunks, rest) = bytes.as_chunks::<4>();
        if !rest.is_empty() || chunks.len() != len {
            return None;
        }
        let audio = chunks.iter().map(|b| f32::from_le_bytes(*b)).collect();
        Some((audio, rate, words))
    }

    fn write_cached(
        base: &std::path::Path,
        source: &str,
        spoken: &str,
        audio: &[f32],
        rate: u32,
        words: &[crate::model_families::EngineWord],
    ) {
        let mut meta = format!("{source}\n{spoken}\n{rate} {}\n", audio.len());
        for w in words {
            let end = w.end.map_or("-".to_string(), |e| e.to_string());
            meta.push_str(&format!(
                "{} {} {} {end} {}\n",
                w.text.start, w.text.end, w.start, w.sample_rate
            ));
        }
        // The audio first: the words file names its length and marks the
        // entry complete.
        let bytes: Vec<u8> = audio.iter().flat_map(|s| s.to_le_bytes()).collect();
        std::fs::write(base.with_extension("f32"), bytes).unwrap();
        std::fs::write(base.with_extension("txt"), meta).unwrap();
    }

    /// Calibration of the estimate against Kokoro's own word timings, on the
    /// pt and en corpora: the mean absolute error of the word starts must
    /// stay under 120 ms. It needs a Kokoro model with the durations output
    /// (WP I and the model of WP J) and the bundled espeak-ng:
    ///
    /// CALIBRATION_MODEL_DIR=<kokoro dir> ESPEAK_NG_BIN=<espeak-ng>
    /// ESPEAK_NG_DATA=<espeak-ng-data> cargo test --lib calibration -- --ignored --nocapture
    ///
    /// CALIBRATION_LINES limits the lines read from each corpus.
    /// CALIBRATION_CACHE=<dir> keeps each line's audio and engine words
    /// there, so a later run with other constants skips the synthesis.
    #[test]
    #[ignore = "needs a Kokoro model with durations and espeak-ng"]
    fn calibration_against_kokoro_durations() {
        use crate::model_families::{
            kokoro::Kokoro, LoadContext, ModelFamily, StreamControl, SynthesisRequest,
            WordTimingSupport,
        };
        let env = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("set {k}"));
        let dir = std::path::PathBuf::from(env("CALIBRATION_MODEL_DIR"));
        let ctx = LoadContext {
            model_dir: &dir,
            cache_dir: None,
            espeak_bin: Some(env("ESPEAK_NG_BIN").into()),
            espeak_data: Some(env("ESPEAK_NG_DATA").into()),
            num_threads: 4,
        };
        let mut engine = Kokoro.load(&ctx).expect("the model loads");
        assert_ne!(
            engine.word_timing(),
            WordTimingSupport::None,
            "this Kokoro build or model reports no word timings"
        );
        let limit: usize = std::env::var("CALIBRATION_LINES")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(usize::MAX);
        let cache = std::env::var("CALIBRATION_CACHE")
            .ok()
            .map(std::path::PathBuf::from);
        if let Some(c) = &cache {
            std::fs::create_dir_all(c).expect("the cache folder");
        }
        let corpus_dir = concat!(env!("CARGO_MANIFEST_DIR"), "/src/language/corpus");
        for (lang, file, voice) in [
            (Lang::PtBr, "pt.txt", "pf_dora"),
            (Lang::EnUs, "en.txt", "af_heart"),
        ] {
            let corpus = std::fs::read_to_string(format!("{corpus_dir}/{file}")).unwrap();
            // What the cached audio came from: another model or voice
            // misses the cache.
            let source = format!("{} {voice}", model_fingerprint(&dir));
            let mut errors_ms: Vec<f64> = Vec::new();
            for (index, line) in corpus
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .take(limit)
                .enumerate()
            {
                let spoken = match crate::normalizer::for_language(lang) {
                    Some(n) => n.normalize(line, &[]),
                    None => line.to_string(),
                };
                let cached = cache
                    .as_ref()
                    .map(|c| c.join(format!("{}-{index}", lang.tag())))
                    .and_then(|base| read_cached(&base, &source, &spoken).map(|hit| (base, hit)));
                let (audio, rate, engine_words) = match cached {
                    Some((_, hit)) => hit,
                    None => {
                        let mut audio: Vec<f32> = Vec::new();
                        let mut rate = 0;
                        let mut engine_words = Vec::new();
                        engine
                            .synthesize_timed(
                                &SynthesisRequest {
                                    text: &spoken,
                                    voice,
                                    lang: None,
                                    speed: 1.0,
                                },
                                &mut |samples, r| {
                                    rate = r;
                                    audio.extend(samples);
                                },
                                &mut |w| engine_words.push(w),
                                &StreamControl::unbounded(),
                            )
                            .expect("synthesis");
                        if let Some(c) = &cache {
                            write_cached(
                                &c.join(format!("{}-{index}", lang.tag())),
                                &source,
                                &spoken,
                                &audio,
                                rate,
                                &engine_words,
                            );
                        }
                        (audio, rate, engine_words)
                    }
                };
                errors_ms.extend(start_errors_ms(&spoken, lang, &audio, rate, &engine_words));
            }
            assert!(
                !errors_ms.is_empty(),
                "{file}: the engine reported no words"
            );
            errors_ms.sort_by(f64::total_cmp);
            let mean = errors_ms.iter().sum::<f64>() / errors_ms.len() as f64;
            let p90 = errors_ms[errors_ms.len() * 9 / 10];
            println!(
                "calibration {file}: {} words, mean {mean:.0} ms, p90 {p90:.0} ms, max {:.0} ms",
                errors_ms.len(),
                errors_ms.last().unwrap()
            );
            assert!(mean < 120.0, "{file}: mean start error {mean:.0} ms");
        }
    }
}
