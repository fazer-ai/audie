//! What each word of a spoken text weighs.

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

/// Weight of each Latin letter on top of the syllables: a word with more
/// consonants around its vowels takes longer to say.
pub const LETTER_WEIGHT: f32 = 0.3;

/// Weight of each `.`, `/`, `:`, `@` or `_` inside a word, which the engine
/// reads aloud ("fazer.ai", "GPU/CPU", an address).
pub const INNER_SYMBOL_WEIGHT: f32 = 3.0;

/// Weight of an ideogram, a kana or a Devanagari syllable, which have no
/// letters to add: a Latin syllable with its letters weighs about this
/// much, so these scripts keep the starting pace they had.
pub const NON_LATIN_SYLLABLE_WEIGHT: f32 = 1.8;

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
pub(super) fn inner_symbols(word: &str) -> usize {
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
