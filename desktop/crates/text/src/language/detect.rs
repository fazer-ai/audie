//! Splitting a text into runs of the two languages of a read.

use std::ops::Range;

use lingua::{LanguageDetector, LanguageDetectorBuilder};

use super::ranges::{clause_ranges, enclosed_ranges, ends_sentence, sentence_ranges};
use super::words::{function_word_votes, word_count};
use super::{Lang, ReadLanguages, Segment};

/// A run needs this many words to be judged at all. In Japanese and
/// Chinese, two characters count as a word.
pub(super) const MIN_WORDS: usize = 3;
/// The detector's confidence that makes a passage inside a sentence (a
/// clause, a quote) of the other language.
pub(super) const MIN_CONFIDENCE: f64 = 0.8;
/// The confidence that makes a whole sentence of a language: the more
/// likely of the two. Measured on the corpus, a higher bar keeps more
/// sentences in the language before them and errs more often.
const SENTENCE_CONFIDENCE: f64 = 0.5;
/// Sentences shorter than this switch only at [`MIN_CONFIDENCE`].
pub(super) const LONG_SENTENCE_WORDS: usize = 6;

/// Splits the chunks of one read into runs of its languages.
pub struct Segmenter {
    primary: Lang,
    /// `None` with a single language, or two that detection cannot tell apart.
    pair: Option<Pair>,
}

impl Segmenter {
    /// Builds the detector of the pair. The language models load on their first
    /// use and are shared by every segmenter of the process.
    pub fn new(languages: ReadLanguages) -> Self {
        let pair = languages
            .secondary
            .filter(|second| second.detected_apart_from(languages.primary))
            .map(|secondary| Pair::new(languages.primary, secondary));
        Self {
            primary: languages.primary,
            pair,
        }
    }

    /// Splits `text` into runs of the read's languages (see the module docs).
    /// With a single language, or two that detection cannot tell apart, the
    /// whole text is one run of the main language.
    pub fn split(&self, text: &str) -> Vec<Segment> {
        self.split_after(text, self.primary).0
    }

    /// [`Self::split`] for a chunk that follows one whose last sentence was in
    /// `previous` (a short first sentence keeps that language), with the
    /// language of this chunk's last sentence.
    pub fn split_after(&self, text: &str, previous: Lang) -> (Vec<Segment>, Lang) {
        let Some(pair) = &self.pair else {
            return (paint(text, self.primary, &[], &[]), self.primary);
        };
        let mut previous = pair.nearest(previous);
        let mut sentences: Vec<Painted> = Vec::new();
        let mut passages: Vec<Painted> = Vec::new();
        for range in sentence_ranges(text) {
            let sentence = &text[range.clone()];
            let lang = pair.sentence_language(sentence, previous);
            let foreign = pair.other(lang);
            previous = lang;
            passages.extend(
                pair.foreign_passages(sentence, lang)
                    .into_iter()
                    .map(|passage| {
                        (
                            range.start + passage.start..range.start + passage.end,
                            foreign,
                        )
                    }),
            );
            sentences.push((range, lang));
        }
        (paint(text, self.primary, &sentences, &passages), previous)
    }
}

/// Two languages detection tells apart, with their detector.
struct Pair {
    primary: Lang,
    secondary: Lang,
    detector: LanguageDetector,
}

impl Pair {
    fn new(primary: Lang, secondary: Lang) -> Self {
        let languages = [primary.lingua(), secondary.lingua()];
        Self {
            primary,
            secondary,
            detector: LanguageDetectorBuilder::from_languages(&languages).build(),
        }
    }

    fn other(&self, lang: Lang) -> Lang {
        if lang == self.primary {
            self.secondary
        } else {
            self.primary
        }
    }

    /// `lang` when it is of the pair, else the main language.
    fn nearest(&self, lang: Lang) -> Lang {
        if lang == self.secondary {
            self.secondary
        } else {
            self.primary
        }
    }

    /// Whether the detector gives `lang` at least `bar` for a run long enough
    /// to judge.
    fn sure_of(&self, text: &str, lang: Lang, bar: f64) -> bool {
        word_count(text) >= MIN_WORDS
            && self
                .detector
                .compute_language_confidence(text, lang.lingua())
                >= bar
    }

    /// The language of a sentence that follows one in `previous`. Function
    /// words only one of the two languages has decide first ("o", "para" and
    /// "com" are Portuguese next to English, whatever brand names the sentence
    /// carries). Without that evidence, the more likely language wins. A short
    /// sentence stays in `previous`.
    fn sentence_language(&self, sentence: &str, previous: Lang) -> Lang {
        if word_count(sentence) < MIN_WORDS {
            return previous;
        }
        let other = self.other(previous);
        match function_word_votes(sentence, previous, other) {
            (0, o) if o > 0 => other,
            (p, 0) if p > 0 => previous,
            _ if self.sure_of(sentence, other, sentence_bar(sentence)) => other,
            _ => previous,
        }
    }

    /// The passages of a sentence in `lang` that are surely in the other
    /// language, in bytes of the sentence. One that is the whole sentence
    /// changes nothing and is left out.
    fn foreign_passages(&self, sentence: &str, lang: Lang) -> Vec<Range<usize>> {
        let switches = |range: &Range<usize>| self.passage_switches(&sentence[range.clone()], lang);
        let enclosed: Vec<_> = enclosed_ranges(sentence)
            .into_iter()
            .filter(switches)
            .collect();
        let inside_enclosed = |clause: &Range<usize>| {
            enclosed
                .iter()
                .any(|e| clause.start >= e.start && clause.end <= e.end)
        };
        let mut passages: Vec<_> = clause_ranges(sentence)
            .into_iter()
            .filter(|clause| !inside_enclosed(clause) && switches(clause))
            .collect();
        passages.extend(enclosed);
        passages.retain(|range| sentence[range.clone()].trim() != sentence.trim());
        passages
    }

    /// Whether a passage inside a sentence in `lang` is in the other language:
    /// the detector is sure of it and it has no function word only `lang` has.
    fn passage_switches(&self, passage: &str, lang: Lang) -> bool {
        let foreign = self.other(lang);
        function_word_votes(passage, lang, foreign).0 == 0
            && self.sure_of(passage, foreign, MIN_CONFIDENCE)
    }
}

/// The detector's bar for a sentence to switch: the more likely language
/// for a sentence of [`LONG_SENTENCE_WORDS`] or more, the passage bar for a
/// shorter one, where a single foreign term weighs more.
fn sentence_bar(sentence: &str) -> f64 {
    if word_count(sentence) >= LONG_SENTENCE_WORDS {
        SENTENCE_CONFIDENCE
    } else {
        MIN_CONFIDENCE
    }
}

/// A range of the text and its language.
type Painted = (Range<usize>, Lang);

/// The runs of `text`: each byte takes the language of the sentence over it, or
/// of the passage inside that sentence, then runs of the same language merge. A
/// foreign passage takes the marks right after it but not the spaces around it.
fn paint(text: &str, primary: Lang, sentences: &[Painted], passages: &[Painted]) -> Vec<Segment> {
    let mut lang_at = vec![primary; text.len()];
    for (range, lang) in sentences {
        lang_at[range.clone()].fill(*lang);
    }
    for (range, lang) in passages {
        let rest = &text[range.end..];
        let tail = rest.len()
            - rest
                .trim_start_matches(|c| ends_sentence(c) && c != '\n')
                .len();
        let end = range.end + tail;
        let inner = &text[range.start..end];
        let start = end - inner.trim_start().len();
        let end = range.start + inner.trim_end().len();
        if start < end {
            lang_at[start..end].fill(*lang);
        }
    }
    let mut runs: Vec<Segment> = Vec::new();
    let mut start = 0;
    for (i, _) in text.char_indices().skip(1) {
        if lang_at[i] != lang_at[start] {
            runs.push(Segment::new(&text[start..i], lang_at[start]));
            start = i;
        }
    }
    if start < text.len() {
        runs.push(Segment::new(&text[start..], lang_at[start]));
    }
    merge_blank_runs(runs)
}

/// A run with nothing to read (spaces, marks) joins the run before it.
fn merge_blank_runs(runs: Vec<Segment>) -> Vec<Segment> {
    let mut out: Vec<Segment> = Vec::new();
    for run in runs {
        let blank = !run.text.chars().any(char::is_alphanumeric);
        match out.last_mut() {
            Some(last) if blank || last.lang == run.lang => last.text.push_str(&run.text),
            _ => out.push(run),
        }
    }
    out
}
