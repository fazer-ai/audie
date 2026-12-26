//! The phonemes of a text as Kokoro-82M takes them, each with the word of the text it sounds.

mod canora;
mod groups;
mod heard;
mod symbols;
#[cfg(test)]
mod tests;
mod units;
mod vocab;

use std::ops::Range;

use groups::Groups;
use heard::Heard;
use units::{Part, Unit};

use crate::Language;
use crate::phonemizer::{Phonemizer, PhonemizerError};

/// How the alphabet of the phonemizer becomes the phonemes a model was trained on. English is
/// written the same way for every model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Style {
    /// Letter by letter: how the app has always read other languages with Kokoro-82M.
    Plain,
    /// As misaki, the pipeline Kokoro-82M was trained with, which a model tuned from it expects:
    /// some tied letters become one symbol, and quotes and brackets are not spoken. In Portuguese,
    /// words espeak-ng misreads are respelled first, as Canora does.
    Tied,
}

/// One phoneme for the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Token {
    pub(crate) id: i64,
    /// Its word in [`Phonemes::words`]. None for punctuation and spaces.
    pub(crate) word: Option<usize>,
}

impl Token {
    /// The punctuation that pauses, `;:,.!?`.
    pub(crate) const PAUSES: Range<i64> = 1..7;
}

/// A text as phonemes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Phonemes {
    pub(crate) tokens: Vec<Token>,
    /// Bytes of the text of each word, in order and without overlap, with no quotes or brackets
    /// around it. A few words spoken as one, such as "of the", are one word here.
    pub(crate) words: Vec<Range<usize>>,
}

/// Writes `text` in phonemes.
///
/// The phonemes come from whole passages between punctuation, because words change next to others.
/// Which word each belongs to is found by counting, and only where the counts differ (a number read
/// as several words) are the words of that passage asked for one by one.
pub(crate) fn phonemize(
    text: &str,
    language: Language,
    style: Style,
    phonemizer: &mut dyn Phonemizer,
) -> Result<Phonemes, PhonemizerError> {
    let rules = Rules::of(language, style);
    let parts = rules.split(text);
    let passages: Vec<&[Unit]> = parts.iter().filter_map(Part::words).collect();
    if passages.is_empty() {
        return Ok(Phonemes::default());
    }
    let lines: Vec<String> = passages.iter().map(|units| units::joined(units)).collect();
    let heard: Vec<Heard> = ask(phonemizer, language, &lines)?
        .iter()
        .map(|ipa| rules.hear(ipa))
        .collect();

    let unclear: Vec<&str> = passages
        .iter()
        .zip(&heard)
        .filter(|(units, heard)| units.len() != heard.words.len())
        .flat_map(|(units, _)| units.iter().map(|unit| unit.text.as_str()))
        .collect();
    let alone = if unclear.is_empty() {
        Vec::new()
    } else {
        // The text is spoken all the same without this. Only its words are marked more coarsely.
        ask(phonemizer, language, &unclear).unwrap_or_else(|error| {
            tracing::warn!(%error, "the words could not be heard one by one");
            Vec::new()
        })
    };
    let mut alone = alone.iter().map(|ipa| rules.hear(ipa).words);

    let spoken = passages
        .iter()
        .zip(heard)
        .map(|(units, heard)| {
            let alone: Vec<Vec<String>> = if units.len() == heard.words.len() {
                Vec::new()
            } else {
                alone.by_ref().take(units.len()).collect()
            };
            let groups = Groups::pair(&heard.words, units.len(), &alone);
            (heard, groups)
        })
        .collect();
    Ok(rules.write(text, &parts, spoken))
}

fn ask(
    phonemizer: &mut dyn Phonemizer,
    language: Language,
    segments: &[impl AsRef<str>],
) -> Result<Vec<String>, PhonemizerError> {
    let segments: Vec<&str> = segments.iter().map(AsRef::as_ref).collect();
    let answers = phonemizer.ipa(language, &segments)?;
    if answers.len() == segments.len() {
        Ok(answers)
    } else {
        Err(PhonemizerError::Stopped {
            detail: format!("{} answers to {} segments", answers.len(), segments.len()),
        })
    }
}

/// What changes from one language and [`Style`] to another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rules {
    English { british: bool },
    Plain,
    Tied { respelled: bool },
}

impl Rules {
    fn of(language: Language, style: Style) -> Self {
        match (language, style) {
            (Language::AmericanEnglish, _) => Self::English { british: false },
            (Language::BritishEnglish, _) => Self::English { british: true },
            (_, Style::Plain) => Self::Plain,
            (_, Style::Tied) => Self::Tied {
                respelled: language == Language::BrazilianPortuguese,
            },
        }
    }

    fn split(self, text: &str) -> Vec<Part> {
        match self {
            Self::English { .. } => units::split_keeping_spaces(text),
            Self::Plain => units::split(text),
            Self::Tied { respelled } => {
                let mut parts = units::split(text);
                parts.retain(|part| !part.is_quote_or_bracket());
                if respelled {
                    for part in &mut parts {
                        if let Part::Words(units) = part {
                            *units = canora::respell(units);
                        }
                    }
                }
                parts
            }
        }
    }

    fn hear(self, ipa: &str) -> Heard {
        match self {
            Self::English { british } => Heard::new(&symbols::english(ipa, british)),
            Self::Plain => Heard::new(ipa),
            Self::Tied { .. } => Heard::new(&symbols::tied(ipa)),
        }
    }

    /// Puts the passages, in the order of the text, back between the punctuation.
    fn write(self, text: &str, parts: &[Part], spoken: Vec<(Heard, Groups)>) -> Phonemes {
        let mut out = Phonemes::default();
        let mut spoken = spoken.into_iter();
        for part in parts {
            match part {
                Part::Marks(marks) => out.push_marks(marks),
                Part::Words(units) => {
                    let Some((heard, groups)) = spoken.next() else {
                        break;
                    };
                    // misaki puts a space between passages ("sˈAs, a").
                    if matches!(self, Self::Tied { .. })
                        && !out.tokens.is_empty()
                        && !heard.sounds.is_empty()
                    {
                        out.push_marks(" ");
                    }
                    out.push_passage(text, units, &heard, &groups);
                }
            }
        }
        // Punctuation alone would be a pause with nothing before or after it.
        if out.tokens.iter().all(|token| token.word.is_none()) {
            return Phonemes::default();
        }
        out.trim();
        out
    }
}

impl Phonemes {
    fn push_marks(&mut self, marks: &str) {
        let ids = marks.chars().filter_map(vocab::id);
        self.tokens.extend(ids.map(|id| Token { id, word: None }));
    }

    fn push_passage(&mut self, text: &str, units: &[Unit], heard: &Heard, groups: &Groups) {
        let first = self.words.len();
        self.words.extend(groups.units.iter().map(|group| {
            let range = units[group.start].range.start..units[group.end - 1].range.end;
            units::without_quotes(text, range)
        }));
        self.tokens.extend(heard.sounds.iter().map(|sound| Token {
            id: sound.id,
            word: sound.word.map(|word| first + groups.of_spoken[word]),
        }));
    }

    /// Drops the spaces at the ends, which punctuation next to the end of the text leaves.
    fn trim(&mut self) {
        let is_space = |token: &Token| Some(token.id) == vocab::id(' ');
        let end = self.tokens.iter().rposition(|token| !is_space(token));
        self.tokens.truncate(end.map_or(0, |last| last + 1));
        let start = self.tokens.iter().position(|token| !is_space(token));
        self.tokens.drain(..start.unwrap_or(0));
    }
}
