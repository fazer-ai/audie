use std::borrow::Cow;
use std::collections::HashMap;
use std::ffi::OsString;
use std::io::Write;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::model::KokoroError;

/// Configuration for locating the espeak-ng binary and its data directory.
///
/// When paths are `None`, falls back to `"espeak-ng"` on PATH with its
/// compiled-in default data directory.
#[derive(Debug, Clone, Default)]
pub struct EspeakConfig {
    /// Path to the espeak-ng binary. Falls back to `"espeak-ng"` on PATH.
    pub bin_path: Option<PathBuf>,
    /// Path to the espeak-ng-data directory. When set, passed via `--path`.
    pub data_path: Option<PathBuf>,
}

/// Map a voice name prefix to an espeak-ng language code.
///
/// Voice names follow the pattern `{prefix}_{name}` where the two-character
/// prefix encodes the language.
pub fn voice_lang(voice: &str) -> &'static str {
    let prefix = &voice[..voice.len().min(2)];
    match prefix {
        "af" | "am" => "en-us",
        "bf" | "bm" => "en-gb",
        "ef" | "em" => "es",
        "ff" => "fr",
        "hf" | "hm" => "hi",
        "if" | "im" => "it",
        "jf" | "jm" => "ja",
        "pf" | "pm" => "pt-br",
        "zf" | "zm" => "cmn",
        _ => "en-us",
    }
}

/// Convert text to phoneme token IDs via espeak-ng, with espeak-ng's IPA as
/// it comes: what Piper voices were trained on.
///
/// # Arguments
/// - `text`: The input text to phonemize
/// - `lang`: espeak-ng language code (e.g. `"en-us"`, `"fr"`, `"ja"`, `"cmn"`)
/// - `vocab`: Mapping from IPA characters to token IDs
///
/// # Returns
/// A `Vec<i64>` of token IDs. Characters not in the vocab are silently dropped,
/// matching the behavior of the Python reference implementation.
pub fn phonemize(
    text: &str,
    lang: &str,
    vocab: &HashMap<char, i64>,
    espeak: &EspeakConfig,
) -> Result<Vec<i64>, KokoroError> {
    let mut run = |segments: &[&str]| espeak_segments(segments, lang, espeak, false);
    Ok(espeak_phonemes_mapped(text, lang, vocab, PhonemeStyle::Plain, &mut run, false)?.ids)
}

/// How espeak-ng's IPA becomes a model's phonemes outside English. English
/// always goes through misaki's espeak rules (see [`phonemize_with_style`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PhonemeStyle {
    /// espeak-ng's IPA as it comes, filtered to the vocabulary: how the app
    /// has always run Kokoro-82M outside English.
    #[default]
    Plain,
    /// Kokoro-82M's own pipeline (misaki `EspeakG2P`), which models
    /// fine-tuned on it expect, such as Canora Portuguese: espeak-ng ties
    /// multi-letter phonemes, the tied pairs misaki maps become single
    /// symbols, language-switch flags go, and quotes and brackets are no
    /// token. For pt-BR, words espeak-ng misreads are respelled first, as
    /// Canora's G2P does.
    Tied,
}

/// Kokoro's phoneme token IDs for `text`. English, in either style, is
/// phonemized the way Kokoro-82M was trained on it: espeak-ng's tied IPA
/// mapped by misaki's `EspeakFallback`, with punctuation kept as written.
/// Other languages follow `style`.
pub fn phonemize_with_style(
    text: &str,
    lang: &str,
    vocab: &HashMap<char, i64>,
    espeak: &EspeakConfig,
    style: PhonemeStyle,
) -> Result<Vec<i64>, KokoroError> {
    let tied = lang.starts_with("en") || style == PhonemeStyle::Tied;
    let mut run = |segments: &[&str]| espeak_segments(segments, lang, espeak, tied);
    Ok(phonemize_mapped(text, lang, vocab, style, &mut run, false)?.ids)
}

/// Phoneme ids of a text, with the word of the text each one sounds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PhonemizedText {
    /// What [`phonemize_with_style`] gives for the same text.
    pub ids: Vec<i64>,
    /// For each id, its word in `words`. `None` for punctuation and spaces.
    pub token_words: Vec<Option<u32>>,
    /// Bytes in the text of each word, in order and without overlap. A
    /// word may be a block of several (a part whose words espeak-ng read in
    /// a way that could not be told apart), and quotes and brackets at its
    /// edges are left out.
    pub words: Vec<Range<usize>>,
}

/// [`phonemize_with_style`] with the word each token belongs to.
///
/// Each phoneme line of a part is split into words at its spaces. When a
/// part gives as many phoneme words as it has words, they pair up in
/// order. When not (a number or a symbol espeak-ng reads as several words,
/// such as "2026" or "$3.50" in English), one more espeak-ng call, with
/// every word of those parts on its own, counts the phoneme words each one
/// gives. If the counts still do not add up, the whole part is one block.
/// The ids always come from the phonemization in context, so the audio is
/// the same as [`phonemize_with_style`]'s.
pub fn phonemize_with_words(
    text: &str,
    lang: &str,
    vocab: &HashMap<char, i64>,
    espeak: &EspeakConfig,
    style: PhonemeStyle,
) -> Result<PhonemizedText, KokoroError> {
    let tied = lang.starts_with("en") || style == PhonemeStyle::Tied;
    let mut run = |segments: &[&str]| espeak_segments(segments, lang, espeak, tied);
    phonemize_mapped(text, lang, vocab, style, &mut run, true)
}

/// Gives espeak-ng's IPA for each segment, one string per segment.
type EspeakRun<'a> = dyn FnMut(&[&str]) -> Result<Vec<String>, KokoroError> + 'a;

/// The phonemization behind [`phonemize_with_style`] and
/// [`phonemize_with_words`], with espeak-ng behind `run`. Without
/// `recount`, a part whose phoneme words do not pair up with its words is
/// a block at once, with no second espeak-ng call.
fn phonemize_mapped(
    text: &str,
    lang: &str,
    vocab: &HashMap<char, i64>,
    style: PhonemeStyle,
    run: &mut EspeakRun<'_>,
    recount: bool,
) -> Result<PhonemizedText, KokoroError> {
    if lang.starts_with("en") {
        english_phonemes_mapped(text, lang, vocab, run, recount)
    } else {
        espeak_phonemes_mapped(text, lang, vocab, style, run, recount)
    }
}

/// One word of a part as espeak-ng gets it, and where it is in the text.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Unit {
    text: String,
    range: Range<usize>,
}

/// A part of the text: words for espeak-ng, or punctuation kept as is.
#[derive(Debug, Clone, PartialEq, Eq)]
enum UnitPart {
    Text(Vec<Unit>),
    Punct(String),
}

fn join_units(units: &[Unit]) -> String {
    units
        .iter()
        .map(|u| u.text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The tokens of one segment's phonemes, with the phoneme word (a run
/// without whitespace that gives at least one token) each belongs to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct SegmentPhonemes {
    ids: Vec<i64>,
    word_of: Vec<Option<usize>>,
    /// The phonemes of each phoneme word, as text.
    words: Vec<String>,
}

/// Counts the phoneme words of a string as its tokens come.
#[derive(Default)]
struct WordRuns {
    out: SegmentPhonemes,
    in_run: bool,
    run: String,
}

impl WordRuns {
    fn push(&mut self, ch: char, vocab: &HashMap<char, i64>) {
        if ch.is_whitespace() {
            self.end_run();
        } else {
            self.in_run = true;
        }
        if let Some(&id) = vocab.get(&ch) {
            self.out.ids.push(id);
            if ch.is_whitespace() {
                self.out.word_of.push(None);
            } else {
                self.out.word_of.push(Some(self.out.words.len()));
                self.run.push(ch);
            }
        }
    }

    fn end_run(&mut self) {
        if self.in_run && !self.run.is_empty() {
            self.out.words.push(std::mem::take(&mut self.run));
        }
        self.in_run = false;
    }

    fn finish(mut self) -> SegmentPhonemes {
        self.end_run();
        self.out
    }
}

/// [`ipa_to_ids`] with the phoneme word of each token: lines are trimmed
/// and joined with nothing between them, and a line break ends a word.
fn ipa_to_phonemes(ipa: &str, vocab: &HashMap<char, i64>) -> SegmentPhonemes {
    let mut runs = WordRuns::default();
    for line in ipa.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        for ch in line.chars() {
            if ch == '_' {
                continue;
            }
            runs.push(ch, vocab);
        }
        runs.end_run();
    }
    runs.finish()
}

/// English phonemes (already mapped to Kokoro's symbols) as tokens, with
/// the phoneme word of each.
fn chars_to_phonemes(phonemes: &str, vocab: &HashMap<char, i64>) -> SegmentPhonemes {
    let mut runs = WordRuns::default();
    for ch in phonemes.chars() {
        runs.push(ch, vocab);
    }
    runs.finish()
}

/// How the phoneme words of a segment go back to its units: the groups of
/// units that become one word each, and the group of each phoneme word.
#[derive(Debug, Clone, PartialEq, Eq)]
struct UnitGroups {
    groups: Vec<Range<usize>>,
    of_phoneme_word: Vec<usize>,
}

/// Pairs the phoneme words of a segment (`context`, as espeak-ng read the
/// part) with its `units` words. One to one when the numbers match. Else,
/// with the phoneme words each unit gives alone (`isolated`): by their
/// counts when those add up, and when not (espeak-ng runs short words
/// together in context, "for a" as one word), by aligning the phonemes of
/// the units alone with those in context, so that only the words run
/// together become one group. Without `isolated`, or when no alignment
/// fits, the whole segment is one group.
fn group_units(context: &[String], units: usize, isolated: Option<&[Vec<String>]>) -> UnitGroups {
    let phoneme_words = context.len();
    let one_group = || UnitGroups {
        groups: std::iter::once(0..units).collect(),
        of_phoneme_word: vec![0; phoneme_words],
    };
    if units == 0 {
        return UnitGroups {
            groups: Vec::new(),
            of_phoneme_word: Vec::new(),
        };
    }
    if phoneme_words == units {
        return UnitGroups {
            groups: (0..units).map(|u| u..u + 1).collect(),
            of_phoneme_word: (0..units).collect(),
        };
    }
    let Some(isolated) = isolated.filter(|i| i.len() == units) else {
        return one_group();
    };
    if isolated.iter().map(Vec::len).sum::<usize>() == phoneme_words {
        return UnitGroups {
            groups: (0..units).map(|u| u..u + 1).collect(),
            of_phoneme_word: isolated
                .iter()
                .enumerate()
                .flat_map(|(u, words)| std::iter::repeat_n(u, words.len()))
                .collect(),
        };
    }
    align_units(context, isolated).unwrap_or_else(one_group)
}

/// Most units one group may join, and most phoneme words one group may take.
const MAX_GROUP_UNITS: usize = 4;
const MAX_GROUP_PHONEME_WORDS: usize = 8;
/// Cost of joining one more unit into a group, in phoneme edits, so that a
/// group only joins words when the phonemes say so.
const JOIN_COST: usize = 1;

/// Phonemes compared for the alignment: no stress or length marks.
fn bare_phonemes<'a>(words: impl IntoIterator<Item = &'a String>) -> Vec<char> {
    words
        .into_iter()
        .flat_map(|w| w.chars())
        .filter(|c| !matches!(c, 'ˈ' | 'ˌ' | 'ː'))
        .collect()
}

fn edit_distance(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let next = (diagonal + usize::from(ca != cb))
                .min(row[j] + 1)
                .min(row[j + 1] + 1);
            diagonal = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[b.len()]
}

/// The cheapest split of the units and of the phoneme words in context
/// into consecutive groups that pair up, each costing the edits between
/// its units' phonemes alone and its phoneme words in context, plus
/// [`JOIN_COST`] for each unit it joins.
fn align_units(context: &[String], isolated: &[Vec<String>]) -> Option<UnitGroups> {
    let (n, m) = (isolated.len(), context.len());
    let mut best = vec![vec![usize::MAX; m + 1]; n + 1];
    let mut step = vec![vec![(0usize, 0usize); m + 1]; n + 1];
    best[0][0] = 0;
    for i in 0..n {
        for j in 0..=m {
            if best[i][j] == usize::MAX {
                continue;
            }
            for a in 1..=MAX_GROUP_UNITS.min(n - i) {
                let alone = bare_phonemes(isolated[i..i + a].iter().flatten());
                for b in 0..=MAX_GROUP_PHONEME_WORDS.min(m - j) {
                    // A group with no phonemes only for units that have none.
                    if (b == 0) != alone.is_empty() {
                        continue;
                    }
                    let heard = bare_phonemes(&context[j..j + b]);
                    let cost = best[i][j] + edit_distance(&alone, &heard) + JOIN_COST * (a - 1);
                    if cost < best[i + a][j + b] {
                        best[i + a][j + b] = cost;
                        step[i + a][j + b] = (a, b);
                    }
                }
            }
        }
    }
    if best[n][m] == usize::MAX {
        return None;
    }
    let mut spans = Vec::new();
    let (mut i, mut j) = (n, m);
    while i > 0 {
        let (a, b) = step[i][j];
        spans.push((i - a..i, b));
        i -= a;
        j -= b;
    }
    spans.reverse();
    let mut out = UnitGroups {
        groups: Vec::new(),
        of_phoneme_word: Vec::with_capacity(m),
    };
    for (g, (units, words)) in spans.into_iter().enumerate() {
        out.groups.push(units);
        out.of_phoneme_word.extend(std::iter::repeat_n(g, words));
    }
    Some(out)
}

/// The groups of every segment. Segments whose phoneme words do not pair
/// up with their units are phonemized again unit by unit, all of them in
/// one `run`, when `recount` allows it.
fn resolve_groups(
    segments: &[(&[Unit], &[String])],
    run: &mut EspeakRun<'_>,
    phonemes_of: &dyn Fn(&str) -> SegmentPhonemes,
    recount: bool,
) -> Vec<UnitGroups> {
    let mismatched: Vec<usize> = segments
        .iter()
        .enumerate()
        .filter(|(_, (units, words))| units.len() != words.len())
        .map(|(i, _)| i)
        .collect();
    let mut isolated: HashMap<usize, Vec<Vec<String>>> = HashMap::new();
    if recount && !mismatched.is_empty() {
        let words: Vec<&str> = mismatched
            .iter()
            .flat_map(|&i| segments[i].0.iter().map(|u| u.text.as_str()))
            .collect();
        match run(&words) {
            Ok(ipa) if ipa.len() == words.len() => {
                let mut each = ipa.iter().map(|ipa| phonemes_of(ipa).words);
                for &i in &mismatched {
                    isolated.insert(i, each.by_ref().take(segments[i].0.len()).collect());
                }
            }
            Ok(_) => log::warn!("espeak-ng gave another number of lines for the words alone"),
            Err(e) => log::warn!("Could not phonemize the words alone: {e}"),
        }
    }
    segments
        .iter()
        .enumerate()
        .map(|(i, (units, words))| {
            group_units(words, units.len(), isolated.get(&i).map(Vec::as_slice))
        })
        .collect()
}

/// Accumulates the phonemized text: ids, the word of each and the words.
#[derive(Default)]
struct Assembly {
    out: PhonemizedText,
}

impl Assembly {
    /// Adds the words of `units` as `groups` makes them, and returns the
    /// index in `words` of the first group.
    fn add_words(&mut self, text: &str, units: &[Unit], groups: &UnitGroups) -> u32 {
        let first = self.out.words.len() as u32;
        for group in &groups.groups {
            let range = units[group.start].range.start..units[group.end - 1].range.end;
            self.out.words.push(trim_word_edges(text, range));
        }
        first
    }

    fn push_segment(&mut self, phonemes: &SegmentPhonemes, groups: &UnitGroups, first: u32) {
        self.out.ids.extend_from_slice(&phonemes.ids);
        self.out
            .token_words
            .extend(phonemes.word_of.iter().map(|w| {
                w.and_then(|w| groups.of_phoneme_word.get(w))
                    .map(|&g| first + g as u32)
            }));
    }

    fn push_plain(&mut self, id: i64) {
        self.out.ids.push(id);
        self.out.token_words.push(None);
    }
}

/// Quotes and brackets around a word are not part of what is read. A word
/// that is only those keeps its range.
fn trim_word_edges(text: &str, range: Range<usize>) -> Range<usize> {
    const EDGES: &[char] = &[
        '\'', '"', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}', '\u{ab}', '\u{bb}', '(', ')',
        '[', ']', '{', '}', '\u{bf}', '\u{a1}', '*', '_',
    ];
    let word = &text[range.clone()];
    let trimmed = word.trim_start_matches(EDGES);
    let start = range.start + (word.len() - trimmed.len());
    let trimmed = trimmed.trim_end_matches(EDGES);
    if trimmed.is_empty() {
        return range;
    }
    start..start + trimmed.len()
}

/// espeak-ng's IPA in `style`, chunk by chunk between punctuation marks,
/// with the word of each token.
fn espeak_phonemes_mapped(
    text: &str,
    lang: &str,
    vocab: &HashMap<char, i64>,
    style: PhonemeStyle,
    run: &mut EspeakRun<'_>,
    recount: bool,
) -> Result<PhonemizedText, KokoroError> {
    let tied = style == PhonemeStyle::Tied;
    let mut parts = split_text_units(text);
    if tied {
        parts.retain(|part| {
            !matches!(
                part,
                UnitPart::Punct(p) if matches!(p.as_str(), "\"" | "(" | ")" | "\u{201c}" | "\u{201d}")
            )
        });
        if lang.starts_with("pt") {
            for part in &mut parts {
                if let UnitPart::Text(units) = part {
                    *units = canora_espeak_units(units);
                }
            }
        }
    }
    if parts.is_empty() {
        return Ok(PhonemizedText::default());
    }

    let segments: Vec<String> = parts
        .iter()
        .filter_map(|part| match part {
            UnitPart::Text(units) => Some(join_units(units)),
            UnitPart::Punct(_) => None,
        })
        .collect();
    let segment_refs: Vec<&str> = segments.iter().map(String::as_str).collect();
    let segment_ipa = if segment_refs.is_empty() {
        Vec::new()
    } else {
        run(&segment_refs)?
    };
    let phonemes_of = |ipa: &str| {
        if tied {
            ipa_to_phonemes(&tied_to_kokoro(ipa), vocab)
        } else {
            ipa_to_phonemes(ipa, vocab)
        }
    };
    let phonemes: Vec<SegmentPhonemes> = segment_ipa.iter().map(|ipa| phonemes_of(ipa)).collect();

    let text_units: Vec<&[Unit]> = parts
        .iter()
        .filter_map(|part| match part {
            UnitPart::Text(units) => Some(units.as_slice()),
            UnitPart::Punct(_) => None,
        })
        .collect();
    let pairs: Vec<(&[Unit], &[String])> = text_units
        .iter()
        .zip(phonemes.iter())
        .map(|(units, p)| (*units, p.words.as_slice()))
        .collect();
    let groups = resolve_groups(&pairs, run, &phonemes_of, recount);

    let mut out = Assembly::default();
    let mut segment_index = 0usize;
    for part in &parts {
        match part {
            UnitPart::Text(units) => {
                if let (Some(chunk), Some(groups)) =
                    (phonemes.get(segment_index), groups.get(segment_index))
                {
                    // Kokoro's pipeline joins chunks with a space ("sˈAs, a").
                    if tied && !out.out.ids.is_empty() && !chunk.ids.is_empty() {
                        if let Some(&space) = vocab.get(&' ') {
                            out.push_plain(space);
                        }
                    }
                    let first = out.add_words(text, units, groups);
                    out.push_segment(chunk, groups, first);
                }
                segment_index += 1;
            }
            UnitPart::Punct(punct) => {
                for id in punct.chars().filter_map(|ch| vocab.get(&ch).copied()) {
                    out.push_plain(id);
                }
            }
        }
    }
    Ok(out.out)
}

/// English as Kokoro phonemes (see [`english_phoneme_string`]), with the
/// word of each token.
fn english_phonemes_mapped(
    text: &str,
    lang: &str,
    vocab: &HashMap<char, i64>,
    run: &mut EspeakRun<'_>,
    recount: bool,
) -> Result<PhonemizedText, KokoroError> {
    let parts = split_punctuation_units(text);
    let segments: Vec<String> = parts
        .iter()
        .filter_map(|part| match part {
            UnitPart::Text(units) => Some(join_units(units)),
            UnitPart::Punct(_) => None,
        })
        .collect();
    let segment_refs: Vec<&str> = segments.iter().map(String::as_str).collect();
    let segment_ipa: Vec<String> = if segment_refs.is_empty() {
        Vec::new()
    } else {
        run(&segment_refs)?
            .iter()
            .map(|ipa| clean_espeak_output(ipa))
            .collect()
    };

    // The phonemes as the whole text gives them, which the audio uses.
    let mut whole = String::new();
    let mut ipa_iter = segment_ipa.iter();
    for part in &parts {
        match part {
            UnitPart::Text(_) => {
                if let Some(ipa) = ipa_iter.next() {
                    whole.push_str(ipa);
                }
            }
            UnitPart::Punct(punct) => whole.push_str(punct),
        }
    }
    let whole = english_espeak_to_kokoro(&whole, lang);
    let whole_ids: Vec<i64> = whole
        .trim()
        .chars()
        .filter_map(|ch| vocab.get(&ch).copied())
        .collect();

    // The same mapping piece by piece: none of misaki's replacements spans
    // a space or a punctuation mark, so the pieces put together give the
    // same phonemes (checked below).
    let phonemes_of = |ipa: &str| {
        chars_to_phonemes(
            &english_espeak_to_kokoro(&clean_espeak_output(ipa), lang),
            vocab,
        )
    };
    let pieces: Vec<String> = {
        let mut ipa_iter = segment_ipa.iter();
        parts
            .iter()
            .filter_map(|part| match part {
                UnitPart::Text(_) => ipa_iter
                    .next()
                    .map(|ipa| english_espeak_to_kokoro(ipa, lang)),
                UnitPart::Punct(punct) => Some(english_espeak_to_kokoro(punct, lang)),
            })
            .collect()
    };
    let joined: String = pieces.concat();
    let lead = joined.len() - joined.trim_start().len();
    let tail = joined.trim_end().len();

    let text_units: Vec<&[Unit]> = parts
        .iter()
        .filter_map(|part| match part {
            UnitPart::Text(units) => Some(units.as_slice()),
            UnitPart::Punct(_) => None,
        })
        .collect();
    let text_phonemes: Vec<SegmentPhonemes> = {
        let mut ipa_iter = segment_ipa.iter();
        parts
            .iter()
            .filter_map(|part| match part {
                UnitPart::Text(_) => ipa_iter
                    .next()
                    .map(|ipa| chars_to_phonemes(&english_espeak_to_kokoro(ipa, lang), vocab)),
                UnitPart::Punct(_) => None,
            })
            .collect()
    };
    let pairs: Vec<(&[Unit], &[String])> = text_units
        .iter()
        .zip(text_phonemes.iter())
        .map(|(units, p)| (*units, p.words.as_slice()))
        .collect();
    let groups = resolve_groups(&pairs, run, &phonemes_of, recount);

    let mut out = Assembly::default();
    let mut offset = 0usize;
    let mut segment_index = 0usize;
    let mut ipa_iter = segment_ipa.iter();
    for (part, piece) in parts
        .iter()
        .filter(|part| match part {
            UnitPart::Text(_) => ipa_iter.next().is_some(),
            UnitPart::Punct(_) => true,
        })
        .zip(pieces.iter())
    {
        let start = offset;
        offset += piece.len();
        // Only what the whole text keeps once trimmed.
        let keep = |at: usize| at >= lead && at < tail;
        match part {
            UnitPart::Text(units) => {
                let groups = &groups[segment_index];
                let first = out.add_words(text, units, groups);
                let mut runs = WordRuns::default();
                for (i, ch) in piece.char_indices() {
                    let before = runs.out.ids.len();
                    runs.push(ch, vocab);
                    if runs.out.ids.len() > before && !keep(start + i) {
                        runs.out.ids.pop();
                        runs.out.word_of.pop();
                    }
                }
                out.push_segment(&runs.finish(), groups, first);
                segment_index += 1;
            }
            UnitPart::Punct(_) => {
                for (i, ch) in piece.char_indices() {
                    if let (Some(&id), true) = (vocab.get(&ch), keep(start + i)) {
                        out.push_plain(id);
                    }
                }
            }
        }
    }

    if out.out.ids != whole_ids {
        log::warn!("English phonemes piece by piece differ from the whole text's: one block");
        let all: Vec<Unit> = text_units.iter().flat_map(|u| u.iter().cloned()).collect();
        let mut block = PhonemizedText {
            ids: whole_ids,
            ..Default::default()
        };
        if let (Some(first), Some(last)) = (all.first(), all.last()) {
            block
                .words
                .push(trim_word_edges(text, first.range.start..last.range.end));
            block.token_words = whole
                .trim()
                .chars()
                .filter(|ch| vocab.contains_key(ch))
                .map(|ch| (!ch.is_whitespace() && !PUNCTUATION.contains(ch)).then_some(0))
                .collect();
        } else {
            block.token_words = vec![None; block.ids.len()];
        }
        return Ok(block);
    }
    Ok(out.out)
}

/// English text as Kokoro phonemes, the way misaki's espeak fallback
/// (`EspeakFallback` in misaki's `espeak.py`) writes them: espeak-ng with
/// tied multi-letter phonemes, punctuation kept as written with the spaces
/// around it, and espeak's symbols mapped to the ones Kokoro was trained on.
/// Ported from upstream commit 9edd65c.
#[cfg(test)]
fn english_phoneme_string(
    text: &str,
    lang: &str,
    espeak: &EspeakConfig,
) -> Result<String, KokoroError> {
    let parts = split_punctuation_runs(text);
    let segments: Vec<&str> = parts
        .iter()
        .filter_map(|part| match part {
            TextPart::Text(segment) => Some(segment.as_str()),
            TextPart::Punct(_) => None,
        })
        .collect();
    let segment_ipa = if segments.is_empty() {
        Vec::new()
    } else {
        espeak_segments(&segments, lang, espeak, true)?
    };

    let mut ipa = String::new();
    let mut segment_ipa = segment_ipa.iter();
    for part in &parts {
        match part {
            TextPart::Text(_) => {
                if let Some(segment) = segment_ipa.next() {
                    ipa.push_str(&clean_espeak_output(segment));
                }
            }
            TextPart::Punct(punct) => ipa.push_str(punct),
        }
    }
    Ok(english_espeak_to_kokoro(&ipa, lang).trim().to_string())
}

/// A part of the text as one string, for the tests of the splitting.
#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
enum TextPart {
    Text(String),
    /// One punctuation mark, or in English a run of them with the whitespace
    /// around it, as written.
    Punct(String),
}

#[cfg(test)]
fn as_text_parts(parts: Vec<UnitPart>) -> Vec<TextPart> {
    parts
        .into_iter()
        .map(|part| match part {
            UnitPart::Text(units) => TextPart::Text(join_units(&units)),
            UnitPart::Punct(punct) => TextPart::Punct(punct),
        })
        .collect()
}

#[cfg(test)]
fn split_text_parts(text: &str) -> Vec<TextPart> {
    as_text_parts(split_text_units(text))
}

#[cfg(test)]
fn split_punctuation_runs(text: &str) -> Vec<TextPart> {
    as_text_parts(split_punctuation_units(text))
}

/// Adds `ch` (at byte `idx`) to the word being read, or starts one.
fn push_unit_char(current: &mut Option<Unit>, idx: usize, ch: char) {
    let end = idx + ch.len_utf8();
    match current {
        Some(unit) => {
            unit.text.push(ch);
            unit.range.end = end;
        }
        None => {
            *current = Some(Unit {
                text: ch.to_string(),
                range: idx..end,
            })
        }
    }
}

fn end_unit(units: &mut Vec<Unit>, current: &mut Option<Unit>) {
    if let Some(unit) = current.take() {
        units.push(unit);
    }
}

fn flush_units(parts: &mut Vec<UnitPart>, units: &mut Vec<Unit>) {
    if !units.is_empty() {
        parts.push(UnitPart::Text(std::mem::take(units)));
    }
}

/// Splits text into the words espeak-ng reads, between punctuation marks.
/// Whitespace separates words. Newlines end a sentence.
fn split_text_units(text: &str) -> Vec<UnitPart> {
    let mut parts = Vec::new();
    let mut units = Vec::new();
    let mut current = None;

    for (idx, ch) in text.char_indices() {
        let ch_len = ch.len_utf8();
        if let Some(punct) = map_boundary_punctuation(ch) {
            if !is_numeric_connector_between_digits(text, idx, ch_len, ch) {
                end_unit(&mut units, &mut current);
                flush_units(&mut parts, &mut units);
                parts.push(UnitPart::Punct(punct.to_string()));
                continue;
            }
        }

        if ch.is_whitespace() {
            end_unit(&mut units, &mut current);
            continue;
        }

        push_unit_char(&mut current, idx, ch);
    }

    end_unit(&mut units, &mut current);
    flush_units(&mut parts, &mut units);
    parts
}

fn map_boundary_punctuation(ch: char) -> Option<char> {
    match ch {
        '.' | '!' | '?' | ',' | ';' | ':' | '—' | '…' | '"' | '(' | ')' | '\u{201c}'
        | '\u{201d}' => Some(ch),
        '\n' | '\r' => Some('.'),
        _ => None,
    }
}

fn is_numeric_connector_between_digits(text: &str, idx: usize, ch_len: usize, ch: char) -> bool {
    if !matches!(ch, '.' | ',') {
        return false;
    }

    let prev = text[..idx].chars().next_back();
    let next = text[idx + ch_len..].chars().next();

    matches!(
        (prev, next),
        (Some(left), Some(right)) if left.is_ascii_digit() && right.is_ascii_digit()
    )
}

/// Punctuation that misaki keeps as written instead of sending it to espeak.
const PUNCTUATION: &str = ";:,.!?¡¿—…\"«»“”()";

/// Splits English text into words for espeak and runs of punctuation, as
/// upstream does for misaki. A run of punctuation keeps its
/// surrounding whitespace, as kokoro.js's `(\s*[punctuation]+\s*)+` does.
fn split_punctuation_units(text: &str) -> Vec<UnitPart> {
    let mut parts = Vec::new();
    let mut units = Vec::new();
    let mut current = None;
    let mut run = String::new();
    let mut run_has_punct = false;
    // Whether the run has a mark that already pauses. Brackets and quotes
    // do not, so a newline after them still ends the sentence.
    let mut run_pauses = false;

    for (idx, ch) in text.char_indices() {
        // A CR is a newline of its own unless an LF follows it (CRLF).
        if ch == '\r' && text[idx + 1..].starts_with('\n') {
            continue;
        }
        let newline = matches!(ch, '\n' | '\r');
        // A newline ends a sentence, unless punctuation in the run already pauses.
        if newline && !run_pauses {
            end_unit(&mut units, &mut current);
            run.push('.');
            run_has_punct = true;
            run_pauses = true;
        } else if let Some(punct) = misaki_punctuation(text, idx, ch) {
            end_unit(&mut units, &mut current);
            run.push(punct);
            run_has_punct = true;
            run_pauses |= !is_bracket_or_quote(punct);
        } else if ch.is_whitespace() {
            end_unit(&mut units, &mut current);
            if !run.ends_with(' ') {
                run.push(' ');
            }
        } else {
            flush_run(&mut parts, &mut units, &mut run, &mut run_has_punct);
            run_pauses = false;
            push_unit_char(&mut current, idx, ch);
        }
    }
    end_unit(&mut units, &mut current);
    flush_run(&mut parts, &mut units, &mut run, &mut run_has_punct);
    flush_units(&mut parts, &mut units);
    parts
}

/// Marks that wrap words without a pause of their own.
fn is_bracket_or_quote(ch: char) -> bool {
    matches!(ch, '"' | '(' | ')' | '«' | '»' | '\u{201c}' | '\u{201d}')
}

/// Ends a run of whitespace and punctuation. A run with punctuation becomes its
/// own part, plain whitespace stays between the words.
fn flush_run(
    parts: &mut Vec<UnitPart>,
    units: &mut Vec<Unit>,
    run: &mut String,
    has_punct: &mut bool,
) {
    if *has_punct {
        flush_units(parts, units);
        parts.push(UnitPart::Punct(std::mem::take(run)));
    } else {
        run.clear();
    }
    *has_punct = false;
}

/// The punctuation `ch` stands for, if it splits English text. A `.` or `,`
/// between digits stays inside the number.
fn misaki_punctuation(text: &str, idx: usize, ch: char) -> Option<char> {
    match ch {
        '.' | ',' if is_numeric_connector_between_digits(text, idx, ch.len_utf8(), ch) => None,
        _ if PUNCTUATION.contains(ch) => Some(ch),
        _ => None,
    }
}

/// misaki's `EspeakFallback.E2M`, in its order: longest key first.
const ENGLISH_E2M: &[(&str, &str)] = &[
    ("ʔˌn\u{0329}", "ʔn"),
    ("ʔn\u{0329}", "ʔn"),
    ("a^ɪ", "I"),
    ("a^ʊ", "W"),
    ("d^ʒ", "ʤ"),
    ("e^ɪ", "A"),
    ("t^ʃ", "ʧ"),
    ("ɔ^ɪ", "Y"),
    ("ə^l", "ᵊl"),
    ("ʲo", "jo"),
    ("ʲə", "jə"),
    ("e", "A"),
    ("ʲ", ""),
    ("ɚ", "əɹ"),
    ("r", "ɹ"),
    ("x", "k"),
    ("ç", "k"),
    ("ɐ", "ə"),
    ("ɬ", "l"),
    ("\u{0303}", ""),
];

/// Maps espeak-ng's tied English IPA to Kokoro's phonemes, as misaki's
/// `EspeakFallback` does for Kokoro-82M (misaki version other than 2.0):
/// British for `en-gb`, American otherwise.
fn english_espeak_to_kokoro(ipa: &str, lang: &str) -> String {
    let mapped = ENGLISH_E2M
        .iter()
        .fold(ipa.to_string(), |text, (old, new)| text.replace(old, new));
    let mut ps = move_syllabic_marks(&mapped);
    if lang.starts_with("en-gb") {
        ps = ps
            .replace("e^ə", "ɛː")
            .replace("iə", "ɪə")
            .replace("ə^ʊ", "Q");
    } else {
        ps = ps
            .replace("o^ʊ", "O")
            .replace("ɜːɹ", "ɜɹ")
            .replace("ɜː", "ɜɹ")
            .replace("ɪə", "iə")
            .replace('ː', "");
    }
    ps.replace('o', "ɔ")
        .replace('ɾ', "T")
        .replace('ʔ', "t")
        .replace('^', "")
}

/// misaki's `re.sub(r'(\S)̩', r'ᵊ\1', ps).replace(chr(809), '')`: a syllabic
/// consonant gets a schwa before it.
fn move_syllabic_marks(ps: &str) -> String {
    let mut out: Vec<char> = Vec::with_capacity(ps.len());
    for ch in ps.chars() {
        if ch != '\u{0329}' {
            out.push(ch);
            continue;
        }
        if let Some(prev) = out.pop() {
            if !prev.is_whitespace() {
                out.push('ᵊ');
            }
            out.push(prev);
        }
    }
    out.into_iter().collect()
}

/// One segment of espeak-ng output as misaki reads it: lines joined with
/// spaces, pause marks (`_`) and language-switch flags such as `(^e^n)`
/// removed.
fn clean_espeak_output(output: &str) -> String {
    let joined = output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    strip_language_flags(&joined).replace('_', "")
}

const ESPEAK_SEGMENT_SEPARATOR: &str = "\n\n";

#[cfg(test)]
fn phonemize_segments_batch(
    segments: &[&str],
    lang: &str,
    vocab: &HashMap<char, i64>,
    espeak: &EspeakConfig,
    style: PhonemeStyle,
) -> Result<Vec<Vec<i64>>, KokoroError> {
    let tied = style == PhonemeStyle::Tied;
    Ok(espeak_segments(segments, lang, espeak, tied)?
        .iter()
        .map(|ipa| {
            if tied {
                ipa_to_ids(&tied_to_kokoro(ipa), vocab)
            } else {
                ipa_to_ids(ipa, vocab)
            }
        })
        .collect())
}

/// espeak-ng's IPA for each segment, from one espeak-ng call when it gives
/// one line per segment. A segment phonemized on its own may span lines.
fn espeak_segments(
    segments: &[&str],
    lang: &str,
    espeak: &EspeakConfig,
    tied: bool,
) -> Result<Vec<String>, KokoroError> {
    // espeak-ng joins consecutive stdin lines into one clause unless they are
    // separated by a blank line, so blank lines give one output line per segment.
    let batched_input = segments.join(ESPEAK_SEGMENT_SEPARATOR);
    let output = run_espeak(&batched_input, lang, espeak, tied)?;
    let lines: Vec<&str> = output
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();

    // If the one-line-per-segment assumption breaks, fall back to per-segment invocation.
    if lines.len() != segments.len() {
        return segments
            .iter()
            .map(|segment| run_espeak(segment, lang, espeak, tied))
            .collect();
    }

    Ok(lines.iter().map(|line| line.to_string()).collect())
}

/// The tied pairs Kokoro-82M's pipeline merges (misaki 0.9.4
/// `EspeakG2P.e2m`, as Canora's G2P lists them); every other tie and
/// hyphen is dropped.
const TIED_MAP: [(&str, &str); 11] = [
    ("a^ɪ", "I"),
    ("a^ʊ", "W"),
    ("d^z", "ʣ"),
    ("d^ʒ", "ʤ"),
    ("e^ɪ", "A"),
    ("o^ʊ", "O"),
    ("s^s", "S"),
    ("t^s", "ʦ"),
    ("t^ʃ", "ʧ"),
    ("ɔ^ɪ", "Y"),
    ("ə^ʊ", "Q"),
];

/// One line of espeak-ng output under `--tie=^` in Kokoro's symbols:
/// language-switch flags such as `(en)` (tied too: `(e^n)`) removed, the
/// mapped pairs merged, the other ties and hyphens dropped, and the ASCII
/// g as the IPA ɡ.
pub fn tied_to_kokoro(line: &str) -> String {
    let mut out = strip_language_flags(line);
    for (pair, symbol) in TIED_MAP {
        out = out.replace(pair, symbol);
    }
    out.chars()
        .filter(|&c| c != '^' && c != '-')
        .map(|c| if c == 'g' { 'ɡ' } else { c })
        .collect()
}

/// Removes espeak-ng's language-switch flags: `(` then 2 to 12 of
/// `[a-z0-9-]`, each optionally after a tie, an optional tie, then `)`.
fn strip_language_flags(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '(' {
            let mut j = i + 1;
            let mut letters = 0;
            loop {
                let mut k = j;
                if chars.get(k) == Some(&'^') {
                    k += 1;
                }
                match chars.get(k) {
                    Some(c) if c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '-' => {
                        letters += 1;
                        j = k + 1;
                    }
                    _ => break,
                }
            }
            if chars.get(j) == Some(&'^') {
                j += 1;
            }
            if (2..=12).contains(&letters) && chars.get(j) == Some(&')') {
                i = j + 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Respellings Canora's G2P gives espeak-ng for words it misreads (RESPELL
/// in g2p_pt.py, Apache-2.0, EmpirioLabs.ai LLC); the text keeps the real
/// spelling.
const CANORA_RESPELL: &[(&str, &str)] = &[
    ("byte", "baite"),
    ("bytes", "baites"),
    ("quilobyte", "quilobaite"),
    ("quilobytes", "quilobaites"),
    ("megabyte", "megabaite"),
    ("megabytes", "megabaites"),
    ("gigabyte", "gigabaite"),
    ("gigabytes", "gigabaites"),
    ("terabyte", "terabaite"),
    ("terabytes", "terabaites"),
    ("et cetera", "etecétera"),
    ("fahrenheit", "fárenraite"),
    ("celsius", "célsius"),
    ("underline", "ãnderlaine"),
    ("versus", "vérsus"),
    ("onu", "onú"),
    ("usp", "úspi"),
    ("puc", "púqui"),
    ("mec", "méqui"),
    ("cep", "cépi"),
    ("pib", "píbi"),
    ("ong", "ôngui"),
    ("ongs", "ônguis"),
    ("sesc", "séski"),
    ("enem", "eném"),
    ("aids", "áidis"),
    ("covid", "covídi"),
    ("unicamp", "unicâmpi"),
    ("unesp", "unéspi"),
    ("unifesp", "unifésspi"),
    ("fuvest", "fuvésti"),
    ("masp", "máspi"),
    ("uerj", "uérj"),
    ("psol", "pessól"),
    ("inep", "inépi"),
    ("ufba", "úfiba"),
    ("fapesp", "fapéspi"),
    ("sabesp", "sabéspi"),
    ("brics", "bríquis"),
    ("pec", "péqui"),
];

/// The words of one chunk as Canora's G2P hands them to espeak-ng: a chunk
/// that is only the verb "é" becomes "éh" (espeak-ng reads the letter's
/// name), only the conjunction "e" becomes "i", and the respellings apply
/// to whole words, ignoring case.
pub fn canora_espeak_form(words: &str) -> String {
    let tokens: Vec<&str> = words.split(' ').collect();
    canora_forms(&tokens)
        .into_iter()
        .map(|(form, _)| form)
        .collect::<Vec<_>>()
        .join(" ")
}

/// [`canora_espeak_form`] on words with their place in the text: a
/// respelling of two words ("et cetera") is one word that covers both.
fn canora_espeak_units(units: &[Unit]) -> Vec<Unit> {
    let tokens: Vec<&str> = units.iter().map(|u| u.text.as_str()).collect();
    let mut at = 0;
    canora_forms(&tokens)
        .into_iter()
        .map(|(text, taken)| {
            let range = units[at].range.start..units[at + taken - 1].range.end;
            at += taken;
            Unit { text, range }
        })
        .collect()
}

/// Canora's form of each word of a chunk, with how many words of `tokens`
/// it stands for (two for a two-word respelling, else one).
fn canora_forms(tokens: &[&str]) -> Vec<(String, usize)> {
    match tokens {
        ["é" | "É"] => return vec![("éh".to_string(), 1)],
        ["e" | "E"] => return vec![("i".to_string(), 1)],
        _ => {}
    }
    let mut out: Vec<(String, usize)> = Vec::with_capacity(tokens.len());
    let mut i = 0;
    while i < tokens.len() {
        // Two-word respellings first ("et cetera").
        if i + 1 < tokens.len() {
            let (lead, first, _) = split_marks(tokens[i]);
            let (_, second, trail) = split_marks(tokens[i + 1]);
            // Marks between the two words make them no pair.
            let joined = first.len() + lead.len() == tokens[i].len()
                && second.len() + trail.len() == tokens[i + 1].len();
            let pair = format!("{first} {second}").to_lowercase();
            if let Some((_, to)) = CANORA_RESPELL
                .iter()
                .find(|(from, _)| joined && *from == pair)
            {
                out.push((format!("{lead}{to}{trail}"), 2));
                i += 2;
                continue;
            }
        }
        let token = tokens[i];
        let (lead, core, trail) = split_marks(token);
        let lower = core.to_lowercase();
        match CANORA_RESPELL.iter().find(|(from, _)| *from == lower) {
            Some((_, to)) => out.push((format!("{lead}{to}{trail}"), 1)),
            None => out.push((token.to_string(), 1)),
        }
        i += 1;
    }
    out
}

/// A combining mark (an accent written as its own code point after its
/// letter), in the blocks Latin text uses.
fn is_combining_mark(c: char) -> bool {
    matches!(c, '\u{0300}'..='\u{036F}' | '\u{1AB0}'..='\u{1AFF}' | '\u{1DC0}'..='\u{1DFF}' | '\u{20D0}'..='\u{20FF}' | '\u{FE20}'..='\u{FE2F}')
}

/// What precedes a word that is not a letter or digit, the word, and what
/// follows it that is not a letter or digit.
fn split_marks(token: &str) -> (&str, &str, &str) {
    let start = token
        .char_indices()
        .find(|(_, c)| c.is_alphanumeric())
        .map(|(i, _)| i)
        .unwrap_or(token.len());
    // The last letter or digit and the combining marks right after it.
    let mut end = token
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_alphanumeric())
        .map(|(i, c)| i + c.len_utf8())
        .unwrap_or(start)
        .max(start);
    if end > start {
        end += token[end..]
            .chars()
            .take_while(|c| is_combining_mark(*c))
            .map(char::len_utf8)
            .sum::<usize>();
    }
    (&token[..start], &token[start..end], &token[end..])
}

/// espeak-ng keeps its data path in a 160-byte buffer on macOS and Linux and
/// silently falls back to its compiled-in default when the path is longer
/// (e.g. macOS App Translocation paths). Run it from the data directory's
/// parent and pass the short directory name instead.
fn espeak_data_path_arg(data_path: &Path) -> (Option<&Path>, OsString) {
    match (data_path.parent(), data_path.file_name()) {
        (Some(parent), Some(name)) if !parent.as_os_str().is_empty() => {
            (Some(parent), name.to_owned())
        }
        _ => (None, data_path.as_os_str().to_owned()),
    }
}

fn run_espeak(
    input: &str,
    lang: &str,
    espeak: &EspeakConfig,
    tied: bool,
) -> Result<String, KokoroError> {
    let bin = espeak
        .bin_path
        .as_deref()
        .map(|p| p.as_os_str().to_owned())
        .unwrap_or_else(|| std::ffi::OsString::from("espeak-ng"));
    let mut cmd = Command::new(&bin);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.args(["--ipa", "--stdin", "-q", "-v", lang]);
    if tied {
        cmd.arg("--tie=^");
    }
    if let Some(data_path) = espeak.data_path.as_deref() {
        let (dir, arg) = espeak_data_path_arg(data_path);
        if let Some(dir) = dir {
            cmd.current_dir(dir);
        }
        cmd.arg("--path").arg(arg);
    }
    // When using a bundled binary, shared libraries (libespeak-ng.so,
    // libpcaudio.so) are placed next to the binary.  On Linux, the dynamic
    // linker needs LD_LIBRARY_PATH to find them (RPATH may not be set).
    #[cfg(target_os = "linux")]
    if let Some(bin_dir) = espeak.bin_path.as_deref().and_then(|p| p.parent()) {
        cmd.env("LD_LIBRARY_PATH", bin_dir);
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                KokoroError::EspeakNotFound
            } else {
                KokoroError::Io(e)
            }
        })?;

    if let Some(mut stdin) = child.stdin.take() {
        // espeak-ng treats stdin as line-oriented input. Without a final line terminator,
        // the last token can be under-processed. Enforce a canonical, newline-terminated
        // payload as part of this I/O contract.
        let stdin_payload = canonicalize_espeak_stdin_payload(input);
        stdin
            .write_all(stdin_payload.as_bytes())
            .map_err(KokoroError::Io)?;
    }

    let output = child.wait_with_output().map_err(KokoroError::Io)?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(KokoroError::PhonemizerFailed(format!(
            "espeak-ng exited with code {:?}: {stderr}",
            output.status.code()
        )));
    }

    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn canonicalize_espeak_stdin_payload(input: &str) -> Cow<'_, str> {
    if input.ends_with('\n') {
        Cow::Borrowed(input)
    } else {
        Cow::Owned(format!("{input}\n"))
    }
}

#[cfg(test)]
fn ipa_to_ids(ipa: &str, vocab: &HashMap<char, i64>) -> Vec<i64> {
    ipa_to_phonemes(ipa, vocab).ids
}

#[cfg(test)]
mod tests {
    use super::{
        canonicalize_espeak_stdin_payload, clean_espeak_output, english_espeak_to_kokoro,
        english_phoneme_string, espeak_data_path_arg, ipa_to_ids, phonemize,
        phonemize_segments_batch, run_espeak, split_punctuation_runs, split_text_parts,
        EspeakConfig, PhonemeStyle, TextPart, ESPEAK_SEGMENT_SEPARATOR,
    };
    use crate::engines::kokoro::vocab::hardcoded_vocab;
    use std::process::Command;

    fn espeak_available() -> bool {
        Command::new("espeak-ng").arg("--version").output().is_ok()
    }

    /// Fixed espeak-ng output: the first call answers `first`, any later
    /// one (the words counted alone) `alone`, and the calls are recorded.
    fn fixed_espeak<'a>(
        first: &'a [&'a str],
        alone: &'a [&'a str],
        calls: &'a std::cell::RefCell<Vec<Vec<String>>>,
    ) -> impl FnMut(&[&str]) -> Result<Vec<String>, crate::engines::kokoro::KokoroError> + 'a {
        move |segments: &[&str]| {
            let mut calls = calls.borrow_mut();
            calls.push(segments.iter().map(|s| s.to_string()).collect());
            let lines = if calls.len() == 1 { first } else { alone };
            Ok(lines.iter().map(|l| l.to_string()).collect())
        }
    }

    /// The text of each word and the phonemes (as text) each one got.
    fn words_and_phonemes(
        text: &str,
        mapped: &super::PhonemizedText,
        vocab: &std::collections::HashMap<char, i64>,
    ) -> Vec<(String, String)> {
        let by_id: std::collections::HashMap<i64, char> =
            vocab.iter().map(|(c, id)| (*id, *c)).collect();
        mapped
            .words
            .iter()
            .enumerate()
            .map(|(w, range)| {
                let phonemes: String = mapped
                    .ids
                    .iter()
                    .zip(&mapped.token_words)
                    .filter(|(_, tw)| **tw == Some(w as u32))
                    .map(|(id, _)| by_id[id])
                    .collect();
                (text[range.clone()].to_string(), phonemes)
            })
            .collect()
    }

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    /// Each phoneme word of a fixed IPA line goes to its word of the text,
    /// punctuation and the space between words to none, with no second
    /// espeak-ng call when the counts match.
    #[test]
    fn tokens_map_to_their_words_from_fixed_ipa() {
        use super::{phonemize_mapped, PhonemeStyle};
        let vocab = canora_vocab();
        let text = "Olá, mundo  bonito.";
        let calls = std::cell::RefCell::new(Vec::new());
        let mut run = fixed_espeak(&["olˈa", "mˈundʊ bonˈitʊ"], &[], &calls);
        let mapped =
            phonemize_mapped(text, "pt-br", &vocab, PhonemeStyle::Plain, &mut run, true).unwrap();
        assert_eq!(calls.borrow().len(), 1);
        assert_eq!(calls.borrow()[0], ["Olá", "mundo bonito"]);
        assert_eq!(mapped.words, vec![0..4, 6..11, 13..19]);
        assert_eq!(
            words_and_phonemes(text, &mapped, &vocab),
            pairs(&[("Olá", "olˈa"), ("mundo", "mˈundʊ"), ("bonito", "bonˈitʊ")])
        );
        assert_eq!(mapped.ids.len(), mapped.token_words.len());
        let none: Vec<i64> = mapped
            .ids
            .iter()
            .zip(&mapped.token_words)
            .filter(|(_, w)| w.is_none())
            .map(|(id, _)| *id)
            .collect();
        assert_eq!(none, vec![vocab[&','], vocab[&' '], vocab[&'.']]);
    }

    /// A number espeak-ng reads as several words is counted again word by
    /// word, in one call for every part that did not pair up, and its
    /// phoneme words all go to it. The ids stay those of the text in
    /// context.
    #[test]
    fn a_word_read_as_several_is_counted_alone() {
        use super::{phonemize_mapped, PhonemeStyle};
        let vocab = canora_vocab();
        let text = "Em 2026 vamos, e 10 km.";
        let first = [
            "ej dˈojs mˈiw i vˈintʃi i sˈejs vˈɐmʊs",
            "i dˈɛs kilˈomeʈɾʊs",
        ];
        let alone = ["ej", "dˈojs mˈiw i vˈintʃi i sˈejs", "vˈɐmʊs"];
        let calls = std::cell::RefCell::new(Vec::new());
        let mut run = fixed_espeak(&first, &alone, &calls);
        let mapped =
            phonemize_mapped(text, "pt-br", &vocab, PhonemeStyle::Plain, &mut run, true).unwrap();
        assert_eq!(calls.borrow().len(), 2);
        // Only the part that did not pair up is counted again.
        assert_eq!(calls.borrow()[1], ["Em", "2026", "vamos"]);
        let got = words_and_phonemes(text, &mapped, &vocab);
        assert_eq!(
            got[1],
            ("2026".to_string(), "dˈojsmˈiwivˈintʃiisˈejs".to_string())
        );
        assert_eq!(got[2].0, "vamos");
        assert_eq!(got[5], ("km".to_string(), "kilˈomeʈɾʊs".to_string()));

        // Without the recount (the audio-only path) the same ids come out,
        // with each part that did not pair up as one block.
        let calls = std::cell::RefCell::new(Vec::new());
        let mut run = fixed_espeak(&first, &alone, &calls);
        let blocks =
            phonemize_mapped(text, "pt-br", &vocab, PhonemeStyle::Plain, &mut run, false).unwrap();
        assert_eq!(calls.borrow().len(), 1);
        assert_eq!(blocks.ids, mapped.ids);
        assert_eq!(
            blocks
                .words
                .iter()
                .map(|r| &text[r.clone()])
                .collect::<Vec<_>>(),
            ["Em 2026 vamos", "e", "10", "km"]
        );
    }

    /// When the words alone do not add up to the phonemes in context, the
    /// phonemes align them. When espeak-ng cannot say how each word reads
    /// alone, the part is one block.
    #[test]
    fn counts_that_do_not_add_up_are_aligned_or_one_block() {
        use super::{phonemize_mapped, PhonemeStyle};
        let vocab = canora_vocab();
        let text = "Vi 2026 coisas. Fim";
        let first = ["vˈi dˈojs mˈiw vˈintʃi sˈejs kˈojzɐs", "fˈiŋ"];
        let calls = std::cell::RefCell::new(Vec::new());
        // Alone, "2026" reads "dois mil e vinte e seis": eight words in all
        // against six in context.
        let alone = ["vˈi", "dˈojs mˈiw i vˈintʃi i sˈejs", "kˈojzɐs"];
        let mut run = fixed_espeak(&first, &alone, &calls);
        let mapped =
            phonemize_mapped(text, "pt-br", &vocab, PhonemeStyle::Plain, &mut run, true).unwrap();
        assert_eq!(calls.borrow()[1], ["Vi", "2026", "coisas"]);
        assert_eq!(
            words_and_phonemes(text, &mapped, &vocab),
            pairs(&[
                ("Vi", "vˈi"),
                ("2026", "dˈojsmˈiwvˈintʃisˈejs"),
                ("coisas", "kˈojzɐs"),
                ("Fim", "fˈiŋ"),
            ])
        );

        // The words alone come back as another number of lines.
        let calls = std::cell::RefCell::new(Vec::new());
        let mut run = fixed_espeak(&first, &["vˈi", "dˈojs mˈiw"], &calls);
        let mapped =
            phonemize_mapped(text, "pt-br", &vocab, PhonemeStyle::Plain, &mut run, true).unwrap();
        let got = words_and_phonemes(text, &mapped, &vocab);
        assert_eq!(got[0].0, "Vi 2026 coisas");
        assert_eq!(got[1], ("Fim".to_string(), "fˈiŋ".to_string()));
    }

    /// English goes through misaki's mapping piece by piece and still gives
    /// the ids of the whole text: "2026" and "$3.50" each get every
    /// phoneme word espeak-ng reads them as.
    #[test]
    fn english_tokens_map_to_their_words_from_fixed_ipa() {
        use super::{phonemize_mapped, PhonemeStyle};
        let vocab = canora_vocab();
        let text = "In 2026, he paid $3.50.";
        let first = [
            "ɪn twˈɛnti twˈɛnti sˈɪks",
            "hiː pˈe^ɪd θɹˈiː dˈɑːlɚz fˈɪfti sˈɛnts",
        ];
        let alone = [
            "ɪn",
            "twˈɛnti twˈɛnti sˈɪks",
            "hiː",
            "pˈe^ɪd",
            "θɹˈiː dˈɑːlɚz fˈɪfti sˈɛnts",
        ];
        let calls = std::cell::RefCell::new(Vec::new());
        let mut run = fixed_espeak(&first, &alone, &calls);
        let mapped =
            phonemize_mapped(text, "en-us", &vocab, PhonemeStyle::Plain, &mut run, true).unwrap();
        assert_eq!(calls.borrow()[0], ["In 2026", "he paid $3.50"]);
        assert_eq!(calls.borrow()[1], ["In", "2026", "he", "paid", "$3.50"]);
        assert_eq!(
            words_and_phonemes(text, &mapped, &vocab),
            pairs(&[
                ("In", "ɪn"),
                ("2026", "twˈɛntitwˈɛntisˈɪks"),
                ("he", "hi"),
                ("paid", "pˈAd"),
                ("$3.50", "θɹˈidˈɑləɹzfˈɪftisˈɛnts"),
            ])
        );
        let whole: Vec<i64> = "ɪn twˈɛnti twˈɛnti sˈɪks, hi pˈAd θɹˈi dˈɑləɹz fˈɪfti sˈɛnts."
            .chars()
            .map(|c| vocab[&c])
            .collect();
        assert_eq!(mapped.ids, whole);
    }

    /// Canora's two-word respelling is one word over both, and quotes
    /// around a word are not part of its range.
    #[test]
    fn canora_respellings_and_quotes_keep_the_words_in_place() {
        use super::{phonemize_mapped, PhonemeStyle};
        let vocab = canora_vocab();
        let text = "Livros, et cetera, e 'MEC'";
        let calls = std::cell::RefCell::new(Vec::new());
        let mut run = fixed_espeak(&["lˈivɾʊs", "etesˈɛteɾæ", "i mˈɛki"], &[], &calls);
        let mapped =
            phonemize_mapped(text, "pt-br", &vocab, PhonemeStyle::Tied, &mut run, true).unwrap();
        assert_eq!(calls.borrow()[0], ["Livros", "etecétera", "e 'méqui'"]);
        assert_eq!(
            words_and_phonemes(text, &mapped, &vocab),
            pairs(&[
                ("Livros", "lˈivɾʊs"),
                ("et cetera", "etesˈɛteɾæ"),
                ("e", "i"),
                ("MEC", "mˈɛki"),
            ])
        );
    }

    fn words(list: &[&str]) -> Vec<String> {
        list.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn units_pair_up_by_count_or_become_one_group() {
        use super::{group_units, UnitGroups};
        assert_eq!(
            group_units(&words(&["a", "b"]), 2, None),
            UnitGroups {
                groups: vec![0..1, 1..2],
                of_phoneme_word: vec![0, 1]
            }
        );
        let isolated = [
            words(&["ɪn"]),
            words(&["twˈɛnti", "sˈɪks"]),
            words(&["hˈi"]),
        ];
        assert_eq!(
            group_units(
                &words(&["ɪn", "twˈɛnti", "sˈɪks", "hˈi"]),
                3,
                Some(&isolated)
            ),
            UnitGroups {
                groups: vec![0..1, 1..2, 2..3],
                of_phoneme_word: vec![0, 1, 1, 2]
            }
        );
        // A word that gives nothing alone (a symbol espeak-ng skips).
        let isolated = [words(&["ɐ"]), words(&[]), words(&["bˈi"])];
        assert_eq!(
            group_units(&words(&["ɐ", "bˈi"]), 3, Some(&isolated)).of_phoneme_word,
            vec![0, 2]
        );
        // Without the words alone, one group.
        assert_eq!(
            group_units(&words(&["ɐ", "bˈi"]), 3, None).groups,
            vec![0..3]
        );
    }

    /// espeak-ng runs "for a" and "of the" together in context: only those
    /// become one group each, found by their phonemes.
    #[test]
    fn words_run_together_are_found_by_their_phonemes() {
        use super::{group_units, UnitGroups};
        // "the number of the items for a remote server"
        let context = words(&[
            "ðə",
            "nˈʌmbəɹ",
            "ʌvðɪ",
            "ˈItəmz",
            "fɔːɹɐ",
            "ɹɪmˈOt",
            "sˈɜːvəɹ",
        ]);
        let isolated: Vec<Vec<String>> = [
            "ðˈə",
            "nˈʌmbəɹ",
            "ˈʌv",
            "ðˈə",
            "ˈItəmz",
            "fˈɔːɹ",
            "ˈA",
            "ɹɪmˈOt",
            "sˈɜːvəɹ",
        ]
        .iter()
        .map(|w| words(&[w]))
        .collect();
        assert_eq!(
            group_units(&context, 9, Some(&isolated)),
            UnitGroups {
                groups: vec![0..1, 1..2, 2..4, 4..5, 5..7, 7..8, 8..9],
                of_phoneme_word: vec![0, 1, 2, 3, 4, 5, 6]
            }
        );
    }

    /// With espeak-ng: "2026" and "$3.50" in English, which espeak-ng reads
    /// as several words, are resolved by counting each word alone, and the
    /// ids are those of [`phonemize_with_style`].
    #[test]
    fn english_numbers_resolve_with_espeak() {
        use super::{phonemize_with_style, phonemize_with_words};
        let Some(cfg) = test_espeak() else { return };
        let vocab = hardcoded_vocab();
        let text = "In 2026, Dr. Smith paid $3.50.";
        let mapped =
            phonemize_with_words(text, "en-us", &vocab, &cfg, PhonemeStyle::Plain).unwrap();
        assert_eq!(
            mapped.ids,
            phonemize_with_style(text, "en-us", &vocab, &cfg, PhonemeStyle::Plain).unwrap()
        );
        let got = words_and_phonemes(text, &mapped, &vocab);
        let words: Vec<&str> = got.iter().map(|(w, _)| w.as_str()).collect();
        assert_eq!(words, ["In", "2026", "Dr", "Smith", "paid", "$3.50"]);
        for (word, phonemes) in &got {
            assert!(!phonemes.is_empty(), "{word} got no phonemes: {got:?}");
        }
        // Several phoneme words each: more than one stress mark.
        for word in [1, 5] {
            assert!(got[word].1.matches('ˈ').count() >= 2, "{got:?}");
        }
    }

    /// With espeak-ng, over the pt and en corpora in both styles: the ids
    /// never change, and every word that gets tokens lies in the text in
    /// order.
    #[test]
    fn mapped_phonemes_keep_the_ids_on_the_corpus() {
        use super::{phonemize_with_style, phonemize_with_words};
        let Some(cfg) = test_espeak() else { return };
        let vocab = canora_vocab();
        let corpus = concat!(env!("CARGO_MANIFEST_DIR"), "/../../src/language/corpus");
        for (file, lang) in [("pt.txt", "pt-br"), ("en.txt", "en-us")] {
            let text = std::fs::read_to_string(format!("{corpus}/{file}")).unwrap();
            let lines: Vec<&str> = text
                .lines()
                .filter(|l| !l.trim().is_empty())
                .take(60)
                .collect();
            let para = lines.join("\n");
            for style in [PhonemeStyle::Plain, PhonemeStyle::Tied] {
                for line in lines.iter().copied().chain([para.as_str()]) {
                    let mapped = phonemize_with_words(line, lang, &vocab, &cfg, style).unwrap();
                    let ids = phonemize_with_style(line, lang, &vocab, &cfg, style).unwrap();
                    assert_eq!(mapped.ids, ids, "{style:?} {line}");
                    assert_eq!(mapped.token_words.len(), ids.len());
                    for pair in mapped.words.windows(2) {
                        assert!(pair[0].end <= pair[1].start, "{line}: {:?}", mapped.words);
                    }
                    let mut last = 0;
                    for w in mapped.token_words.iter().flatten() {
                        assert!(*w >= last, "{line}");
                        last = *w;
                    }
                }
            }
        }
    }

    #[test]
    fn passes_long_espeak_data_paths_relative_to_their_parent() {
        let long = std::path::PathBuf::from(format!(
            "/private/var/folders/{}/AppTranslocation/fazer.ai reader.app/Contents/Resources/resources/espeak-ng-data",
            "x".repeat(120)
        ));
        let (dir, arg) = espeak_data_path_arg(&long);
        assert_eq!(dir, long.parent());
        assert_eq!(arg, "espeak-ng-data");

        let (dir, arg) = espeak_data_path_arg(std::path::Path::new("espeak-ng-data"));
        assert_eq!((dir, arg.to_str()), (None, Some("espeak-ng-data")));
    }

    #[test]
    fn uses_bundled_data_from_a_path_longer_than_espeak_allows() {
        if !espeak_available() {
            return;
        }
        let bundled = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../resources/espeak-ng-data")
            .canonicalize()
            .unwrap();
        let long_dir = std::env::temp_dir()
            .join("x".repeat(80))
            .join("y".repeat(80));
        std::fs::create_dir_all(&long_dir).unwrap();
        let data = long_dir.join("espeak-ng-data");
        let _ = std::fs::remove_file(&data);
        #[cfg(unix)]
        std::os::unix::fs::symlink(&bundled, &data).unwrap();
        #[cfg(not(unix))]
        return;
        assert!(data.as_os_str().len() > 160);
        let espeak = EspeakConfig {
            bin_path: None,
            data_path: Some(data),
        };
        let ipa = run_espeak("hello", "en-us", &espeak, false).unwrap();
        assert!(ipa.contains("həl"), "{ipa}");
    }

    /// Canora (and Kokoro-82M's own pipeline, misaki) merges exactly these
    /// tied pairs into single symbols, drops every other tie and hyphen,
    /// and removes espeak-ng's language-switch flags.
    #[test]
    fn tied_espeak_output_becomes_kokoro_symbols() {
        use super::tied_to_kokoro;
        assert_eq!(
            tied_to_kokoro("sˈe^ɪ pˈa^ɪ mˈa^ʊ eɾˈɔ^ɪ"),
            "sˈA pˈI mˈW eɾˈY"
        );
        assert_eq!(tied_to_kokoro("t^ʃˈiæ d^ʒˈiæ"), "ʧˈiæ ʤˈiæ");
        assert_eq!(tied_to_kokoro("nˈɐ^̃ʊ^̃"), "nˈɐ̃ʊ̃");
        assert_eq!(tied_to_kokoro("(e^n)mˈi^ːt^ʃɪŋ(p^t-b^r)"), "mˈiːʧɪŋ");
        assert_eq!(tied_to_kokoro("ɡˈato-gato"), "ɡˈatoɡato");
        assert_eq!(tied_to_kokoro("t^ʃˈa^ɪ lə- d^zˈo^ʊ"), "ʧˈI lə ʣˈO");
    }

    /// Words espeak-ng misreads in a chunk of their own, and respellings,
    /// as Canora's G2P gives them to espeak-ng (pt-BR only).
    #[test]
    fn canora_espeak_forms() {
        use super::canora_espeak_form;
        assert_eq!(canora_espeak_form("é"), "éh");
        assert_eq!(canora_espeak_form("É"), "éh");
        assert_eq!(canora_espeak_form("E"), "i");
        assert_eq!(canora_espeak_form("e então"), "e então");
        assert_eq!(
            canora_espeak_form("dez Megabytes por segundo"),
            "dez megabaites por segundo"
        );
        assert_eq!(canora_espeak_form("a ONU e o MEC"), "a onú e o méqui");
        assert_eq!(canora_espeak_form("bytecode"), "bytecode");
        // Marks around a word that are no chunk boundary stay, the word
        // inside is respelled.
        assert_eq!(
            canora_espeak_form("a \u{2018}ONU\u{2019} e o 'MEC'"),
            "a \u{2018}onú\u{2019} e o 'méqui'"
        );
        assert_eq!(canora_espeak_form("[USP]"), "[úspi]");
        // A combining accent belongs to the word: \"onu\" + U+0301 is not
        // \"onu\" (as the composed \"onú\" is not).
        assert_eq!(canora_espeak_form("onu\u{0301}"), "onu\u{0301}");
        assert_eq!(canora_espeak_form("et cetera\u{0301}"), "et cetera\u{0301}");
        assert_eq!(canora_espeak_form("et ceterá"), "et ceterá");
        // A mark that belongs to a symbol after the word stays with it.
        assert_eq!(
            canora_espeak_form("ONU#\u{FE0F}\u{20E3}"),
            "onú#\u{FE0F}\u{20E3}"
        );
        assert_eq!(
            canora_espeak_form("\u{2018}et cetera\u{2019}"),
            "\u{2018}etecétera\u{2019}"
        );
    }

    /// Quotes and brackets end a chunk but are no token in the tied style,
    /// as in Canora's chunker; the plain style keeps them.
    #[test]
    fn tied_style_drops_quote_and_bracket_tokens() {
        use super::phonemize_with_style;
        let Some(cfg) = test_espeak() else { return };
        let vocab = hardcoded_vocab();
        let quote = *vocab.get(&'"').unwrap();
        let tied = phonemize_with_style(
            "ele disse \"sim\" (talvez)",
            "pt-br",
            &vocab,
            &cfg,
            PhonemeStyle::Tied,
        )
        .unwrap();
        assert!(!tied.contains(&quote), "{tied:?}");
        let plain = phonemize_with_style(
            "ele disse \"sim\"",
            "pt-br",
            &vocab,
            &cfg,
            PhonemeStyle::Plain,
        )
        .unwrap();
        assert!(plain.contains(&quote));
    }

    /// Same phonemes as Canora's reference G2P (g2p_pt.py, run on the
    /// bundled espeak-ng) for text the app's normalizer already wrote out.
    #[test]
    fn tied_pt_br_matches_canora_reference() {
        use super::phonemize_with_style;
        let Some(cfg) = test_espeak() else { return };
        let vocab = canora_vocab();
        let cases = [
            ("Você já confirmou a sua presença?", "vosˌe ʒˈa kˌoŋfiɾəmˈow a sˌuæ prˌezˈAŋsæ?"),
            ("O pai dele mora em São Paulo.", "ʊ pˈI dˌely mˈɔɾæ ˈAŋ sɐ̃ʊ̃ pˈWlʊ."),
            (
                "Em quinze de março de dois mil e vinte e seis, a ANVISA aprovou três novos medicamentos.",
                "ˈAŋ kˈiŋzy ʤy mˈaɾəsʊ ʤy dˈoɪz mˈiʊ i vˈiŋʧj i sˈAs, a ˌɐ̃ŋvˈizæ ˌaprovˈow trˈez nˈɔvʊz mˌeʤikæmˈAŋtʊs.",
            ),
            ("Sim, é. E, de repente, a ONU respondeu.", "sˈiŋ, ˈɛ. ˈi, ʤy xˌepˈAŋʧy, a onˈu xˌespoŋdˈeʊ."),
        ];
        for (text, expected) in cases {
            let ids =
                phonemize_with_style(text, "pt-br", &vocab, &cfg, PhonemeStyle::Tied).unwrap();
            let want: Vec<i64> = expected
                .chars()
                .map(|c| {
                    *vocab
                        .get(&c)
                        .unwrap_or_else(|| panic!("{c:?} is not in the vocab"))
                })
                .collect();
            assert_eq!(ids, want, "{text}");
        }
    }

    fn canora_vocab() -> std::collections::HashMap<char, i64> {
        let mut vocab = hardcoded_vocab();
        // Kokoro-82M's config.json ids for the merged symbols.
        for (c, id) in [
            ('A', 24),
            ('I', 25),
            ('O', 31),
            ('Q', 33),
            ('S', 35),
            ('W', 39),
            ('Y', 41),
        ] {
            vocab.insert(c, id);
        }
        vocab
    }

    /// espeak-ng for tests: ESPEAK_NG_BIN / ESPEAK_NG_DATA when set, else
    /// the one on PATH; `None` (the test is skipped) without either.
    fn test_espeak() -> Option<EspeakConfig> {
        if let Ok(bin) = std::env::var("ESPEAK_NG_BIN") {
            return Some(EspeakConfig {
                bin_path: Some(bin.into()),
                data_path: std::env::var("ESPEAK_NG_DATA").ok().map(Into::into),
            });
        }
        espeak_available().then(EspeakConfig::default)
    }

    fn punct(text: &str) -> TextPart {
        TextPart::Punct(text.to_string())
    }

    fn text(text: &str) -> TextPart {
        TextPart::Text(text.to_string())
    }

    #[test]
    fn splits_text_and_punctuation_parts() {
        assert_eq!(
            split_text_parts("Hello, world. Testing!"),
            vec![
                text("Hello"),
                punct(","),
                text("world"),
                punct("."),
                text("Testing"),
                punct("!"),
            ]
        );
    }

    #[test]
    fn keeps_decimal_and_thousands_separators_inside_text() {
        assert_eq!(
            split_text_parts("Version 2.0 reached 1,000 users."),
            vec![text("Version 2.0 reached 1,000 users"), punct(".")]
        );
        assert_eq!(
            split_punctuation_runs("Version 2.0 reached 1,000 users."),
            vec![text("Version 2.0 reached 1,000 users"), punct(".")]
        );
    }

    #[test]
    fn still_splits_comma_when_not_between_digits() {
        assert_eq!(
            split_text_parts("Value 2, next"),
            vec![text("Value 2"), punct(","), text("next")]
        );
        assert_eq!(
            split_punctuation_runs("Value 2, next"),
            vec![text("Value 2"), punct(", "), text("next")]
        );
    }

    /// English punctuation runs keep the spaces around them, as misaki and
    /// kokoro.js do (upstream commit 9edd65c).
    #[test]
    fn english_punctuation_keeps_its_surrounding_spaces() {
        assert_eq!(
            split_punctuation_runs("Hello, world. Testing!"),
            vec![
                text("Hello"),
                punct(", "),
                text("world"),
                punct(". "),
                text("Testing"),
                punct("!"),
            ]
        );
        assert_eq!(
            split_punctuation_runs("Wait \u{2014}\"really\"?"),
            vec![
                text("Wait"),
                punct(" \u{2014}\""),
                text("really"),
                punct("\"?")
            ]
        );
    }

    #[test]
    fn english_newlines_end_a_sentence() {
        assert_eq!(
            split_punctuation_runs("First line\nsecond line"),
            vec![text("First line"), punct("."), text("second line")]
        );
        assert_eq!(
            split_punctuation_runs("Done.\n\nNext"),
            vec![text("Done"), punct(". "), text("Next")]
        );
        assert_eq!(
            split_punctuation_runs("a\r\nb"),
            vec![text("a"), punct("."), text("b")]
        );
    }

    #[test]
    fn english_lone_carriage_return_ends_a_sentence() {
        assert_eq!(
            split_punctuation_runs("first\rsecond"),
            vec![text("first"), punct("."), text("second")]
        );
        assert_eq!(
            split_punctuation_runs("one\r\rtwo"),
            vec![text("one"), punct(". "), text("two")]
        );
    }

    #[test]
    fn english_newline_after_a_bracket_or_quote_ends_a_sentence() {
        assert_eq!(
            split_punctuation_runs("First (example)\nNext"),
            vec![
                text("First"),
                punct(" ("),
                text("example"),
                punct(")."),
                text("Next")
            ]
        );
        assert_eq!(
            split_punctuation_runs("He said \u{201c}go\u{201d}\nThen"),
            vec![
                text("He said"),
                punct(" \u{201c}"),
                text("go"),
                punct("\u{201d}."),
                text("Then")
            ]
        );
        // A mark that already pauses keeps the newline from adding another.
        assert_eq!(
            split_punctuation_runs("(done.)\nNext"),
            vec![punct("("), text("done"), punct(".) "), text("Next")]
        );
        assert_eq!(
            split_punctuation_runs("Items,\nnext"),
            vec![text("Items"), punct(", "), text("next")]
        );
    }

    #[test]
    fn maps_english_espeak_phonemes_like_misaki() {
        assert_eq!(
            english_espeak_to_kokoro("nˈa^ɪn ðˈo^ʊ kˈæɹiɚ flˈuː ɹˈɛd", "en-us"),
            "nˈIn ðˈO kˈæɹiəɹ flˈu ɹˈɛd"
        );
        assert_eq!(
            english_espeak_to_kokoro("t^ʃˈe^ɪn bˈɒtl\u{0329}", "en-us"),
            "ʧˈAn bˈɒtᵊl"
        );
        assert_eq!(
            english_espeak_to_kokoro("ɡˈə^ʊ flˈuː", "en-gb"),
            "ɡˈQ flˈuː"
        );
        assert_eq!(english_espeak_to_kokoro("rˈe^ɪn", "en-gb"), "ɹˈAn");
    }

    /// espeak-ng 1.52's tied IPA for a word and what misaki 0.9.4's
    /// `EspeakFallback` makes of it, read from its backend's `phonemize` and
    /// from `EspeakFallback(british)(token)`. American first, then British.
    const MISAKI_US: &[(&str, &str, &str)] = &[
        ("water", "wˈɔːɾɚ", "wˈɔTəɹ"),
        ("button", "bˈʌʔn\u{0329}", "bˈʌtn"),
        ("bottle", "bˈɑːɾə^l", "bˈɑTᵊl"),
        ("chain", "t^ʃˈe^ɪn", "ʧˈAn"),
        ("now", "nˈa^ʊ", "nˈW"),
        ("boy", "bˈɔ^ɪ", "bˈY"),
        ("judge", "d^ʒˈʌd^ʒ", "ʤˈʌʤ"),
        ("church", "t^ʃˈɜːt^ʃ", "ʧˈɜɹʧ"),
        ("hair", "hˈɛ^ɹ", "hˈɛɹ"),
        ("go", "ɡˈo^ʊ", "ɡˈO"),
        ("cute", "kjˈuːt", "kjˈut"),
        ("garden", "ɡˈɑː^ɹdən", "ɡˈɑɹdən"),
        ("curious", "kjˈʊ^ɹɹi^əs", "kjˈʊɹɹiəs"),
        ("certain", "sˈɜːʔn\u{0329}", "sˈɜɹtn"),
        ("player", "plˈe^ɪɚ", "plˈAəɹ"),
        ("history", "hˈɪstɚɹi", "hˈɪstəɹɹi"),
        ("nature", "nˈe^ɪt^ʃɚ", "nˈAʧəɹ"),
        ("beautiful", "bjˈuːɾifə^l", "bjˈuTifᵊl"),
        ("Bach", "bˈɑːx", "bˈɑk"),
        ("fiancé", "fiˈɑːnsˈe^ɪ", "fiˈɑnsˈA"),
        ("hotel", "ho^ʊtˈɛl", "hOtˈɛl"),
    ];

    const MISAKI_GB: &[(&str, &str, &str)] = &[
        ("water", "wˈɔːtə", "wˈɔːtə"),
        ("bottle", "bˈɒtə^l", "bˈɒtᵊl"),
        ("chain", "t^ʃˈe^ɪn", "ʧˈAn"),
        ("church", "t^ʃˈɜːt^ʃ", "ʧˈɜːʧ"),
        ("hair", "hˈe^ə", "hˈAə"),
        ("near", "nˈi^ə", "nˈiə"),
        ("go", "ɡˈə^ʊ", "ɡˈQ"),
        ("cure", "kjˈʊ^ə", "kjˈʊə"),
        ("curious", "kjˈʊ^əɹi^əs", "kjˈʊəɹiəs"),
        ("nature", "nˈe^ɪt^ʃə", "nˈAʧə"),
        ("loch", "lˈɒx", "lˈɒk"),
        ("hotel", "hə^ʊtˈɛl", "hQtˈɛl"),
    ];

    #[test]
    fn english_espeak_phonemes_map_to_misakis_output() {
        for (lang, cases) in [("en-us", MISAKI_US), ("en-gb", MISAKI_GB)] {
            for (word, ipa, misaki) in cases {
                assert_eq!(
                    english_espeak_to_kokoro(ipa, lang),
                    *misaki,
                    "{lang} {word}"
                );
            }
        }
    }

    /// End to end through espeak-ng: each word comes out as misaki writes it.
    /// These words read the same on espeak-ng 1.51 (CI) and 1.52 (bundled).
    #[test]
    fn english_words_phonemize_like_misaki() {
        let Some(cfg) = test_espeak() else { return };
        for (lang, cases) in [("en-us", MISAKI_US), ("en-gb", MISAKI_GB)] {
            for (word, _, misaki) in cases {
                assert_eq!(
                    english_phoneme_string(word, lang, &cfg).unwrap(),
                    *misaki,
                    "{lang} {word}"
                );
            }
        }
    }

    #[test]
    fn removes_language_switch_flags_and_joins_lines() {
        assert_eq!(
            clean_espeak_output("mɔ̃ (^e^n)kəmpjˈuːtə(^f^r) e"),
            "mɔ̃ kəmpjˈuːtə e"
        );
        assert_eq!(clean_espeak_output("fˈɜːst\nsˈɛkənd\n"), "fˈɜːst sˈɛkənd");
        assert_eq!(clean_espeak_output("ɐ_ kˈæt"), "ɐ kˈæt");
    }

    #[test]
    fn phonemizes_english_with_spaces_after_punctuation() {
        let Some(cfg) = test_espeak() else { return };
        assert_eq!(
            english_phoneme_string("Hello, nine.", "en-us", &cfg).unwrap(),
            "həlˈO, nˈIn."
        );
        assert_eq!(
            english_phoneme_string("Say \"boy\" (now).", "en-us", &cfg).unwrap(),
            "sˈA \"bˈY\" (nˈW)."
        );
    }

    /// Kokoro's English goes through misaki's rules in either style, Piper's
    /// `phonemize` keeps espeak-ng's IPA as it comes.
    #[test]
    fn english_uses_misaki_rules_in_kokoro_only() {
        use super::phonemize_with_style;
        let Some(cfg) = test_espeak() else { return };
        let vocab = hardcoded_vocab();
        let ids = |s: &str| -> Vec<i64> { s.chars().map(|c| vocab[&c]).collect() };
        for style in [PhonemeStyle::Plain, PhonemeStyle::Tied] {
            assert_eq!(
                phonemize_with_style("nine boys", "en-us", &vocab, &cfg, style).unwrap(),
                ids("nˈIn bˈYz"),
                "{style:?}"
            );
        }
        assert_eq!(
            phonemize("nine boys", "en-us", &vocab, &cfg).unwrap(),
            ids("nˈaɪn bˈɔɪz")
        );
    }

    #[test]
    fn appends_trailing_newline_for_espeak_stdin() {
        assert_eq!(canonicalize_espeak_stdin_payload("America"), "America\n");
    }

    #[test]
    fn keeps_single_trailing_newline_for_espeak_stdin() {
        assert_eq!(canonicalize_espeak_stdin_payload("America\n"), "America\n");
    }

    #[test]
    fn espeak_output_is_stable_with_or_without_trailing_newline() {
        if !espeak_available() {
            return;
        }

        let cfg = EspeakConfig::default();
        let without_newline =
            run_espeak("America", "en-us", &cfg, false).expect("espeak should succeed");
        let with_newline =
            run_espeak("America\n", "en-us", &cfg, false).expect("espeak should succeed");
        assert_eq!(
            without_newline.trim(),
            with_newline.trim(),
            "stdin canonicalization must prevent final-token truncation"
        );
    }

    #[test]
    fn phonemize_keeps_terminal_schwa_for_america() {
        if !espeak_available() {
            return;
        }

        let vocab = hardcoded_vocab();
        let cfg = EspeakConfig::default();
        let ids = phonemize("America", "en-us", &vocab, &cfg).expect("phonemize should succeed");
        let schwa_id = *vocab
            .get(&'ə')
            .expect("hardcoded vocab should include schwa");
        assert_eq!(
            ids.last(),
            Some(&schwa_id),
            "terminal schwa should be preserved for 'America'"
        );
    }

    const MULTI_SEGMENT_SEGMENTS: [&str; 5] = [
        "reader multi paragraph test",
        "The first paragraph is short",
        "but it has commas",
        "and a question",
        "It also ends with a period",
    ];

    #[test]
    fn batched_espeak_emits_one_line_per_segment() {
        if !espeak_available() {
            return;
        }

        let cfg = EspeakConfig::default();
        let output = run_espeak(
            &MULTI_SEGMENT_SEGMENTS.join(ESPEAK_SEGMENT_SEPARATOR),
            "en-us",
            &cfg,
            false,
        )
        .expect("espeak should succeed");
        let lines = output
            .lines()
            .filter(|line| !line.trim().is_empty())
            .count();
        assert_eq!(
            lines,
            MULTI_SEGMENT_SEGMENTS.len(),
            "a single espeak-ng call must phonemize every segment (no per-segment fallback)"
        );
    }

    #[test]
    fn batched_phonemization_matches_per_segment_phonemization() {
        if !espeak_available() {
            return;
        }

        let vocab = hardcoded_vocab();
        let cfg = EspeakConfig::default();
        let batched = phonemize_segments_batch(
            &MULTI_SEGMENT_SEGMENTS,
            "en-us",
            &vocab,
            &cfg,
            PhonemeStyle::Plain,
        )
        .expect("batched phonemize should succeed");
        let individual: Vec<Vec<i64>> = MULTI_SEGMENT_SEGMENTS
            .iter()
            .map(|segment| {
                let output =
                    run_espeak(segment, "en-us", &cfg, false).expect("espeak should succeed");
                ipa_to_ids(&output, &vocab)
            })
            .collect();
        assert_eq!(batched, individual);
    }
}
