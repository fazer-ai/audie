//! The languages a read speaks, and which language each passage is in.
//!
//! A person reads in a main language and, optionally, a second one, each
//! with its own voice ([`ReadLanguages`]). The language belongs to the
//! passage, not to the voice: [`Segmenter`] splits a chunk into runs of the
//! main and the second language, so each run gets the normalizer, the
//! pronunciation and the voice of its own language.
//!
//! A run is a whole sentence, a clause between commas, semicolons, colons
//! or dashes, or a passage in parentheses or quotes. Detection runs only
//! between the two languages of the read (lingua, built with that pair).
//! A run is judged only when it has at least three words. A
//! sentence takes the more likely of the two languages
//! (`SENTENCE_CONFIDENCE`), and a passage inside it switches only when
//! the detector gives the other language at least `MIN_CONFIDENCE`. A
//! short sentence takes the language of the sentence before it (the main
//! language for the first one), and a short or doubtful passage the
//! language of its sentence. A single foreign word ("o app usa Machine
//! Learning") never switches.
//!
//! The error rate of every pair is measured on the corpus in
//! `language/corpus/` (see the tests).

mod detect;
mod ranges;
#[cfg(test)]
mod tests;
mod words;

use std::fmt;

use serde::{Deserialize, Serialize};

pub use detect::Segmenter;

use audie_user_text::Redacted;

/// A language the app reads: the languages Kokoro has voices for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Lang {
    #[serde(rename = "en-US")]
    EnUs,
    #[serde(rename = "en-GB")]
    EnGb,
    #[serde(rename = "es")]
    Es,
    #[serde(rename = "fr")]
    Fr,
    #[serde(rename = "hi")]
    Hi,
    #[serde(rename = "it")]
    It,
    #[serde(rename = "ja")]
    Ja,
    #[serde(rename = "pt-BR")]
    PtBr,
    #[serde(rename = "zh")]
    Zh,
}

impl Lang {
    pub const ALL: [Lang; 9] = [
        Lang::PtBr,
        Lang::EnUs,
        Lang::EnGb,
        Lang::Es,
        Lang::Fr,
        Lang::It,
        Lang::Hi,
        Lang::Ja,
        Lang::Zh,
    ];

    /// The BCP-47 tag, as stored in the settings.
    pub fn tag(self) -> &'static str {
        match self {
            Lang::EnUs => "en-US",
            Lang::EnGb => "en-GB",
            Lang::Es => "es",
            Lang::Fr => "fr",
            Lang::Hi => "hi",
            Lang::It => "it",
            Lang::Ja => "ja",
            Lang::PtBr => "pt-BR",
            Lang::Zh => "zh",
        }
    }

    /// The language of a tag or locale (`pt-BR`, `pt_BR`, `en`, `zh-Hans`).
    /// A bare `en` is American English, a bare `pt` Brazilian Portuguese.
    pub fn from_tag(tag: &str) -> Option<Lang> {
        let tag = tag.trim().to_ascii_lowercase().replace('_', "-");
        let base = tag.split('-').next().unwrap_or_default();
        match tag.as_str() {
            "en-gb" | "en-uk" => return Some(Lang::EnGb),
            _ => {}
        }
        match base {
            "en" => Some(Lang::EnUs),
            "es" => Some(Lang::Es),
            "fr" => Some(Lang::Fr),
            "hi" => Some(Lang::Hi),
            "it" => Some(Lang::It),
            "ja" => Some(Lang::Ja),
            "pt" => Some(Lang::PtBr),
            // Cantonese has no voice: the app always read it in Mandarin.
            "zh" | "cmn" | "yue" => Some(Lang::Zh),
            _ => None,
        }
    }

    /// The espeak-ng voice that phonemizes this language.
    pub fn espeak(self) -> &'static str {
        match self {
            Lang::EnUs => "en-us",
            Lang::EnGb => "en-gb",
            Lang::Es => "es",
            Lang::Fr => "fr",
            Lang::Hi => "hi",
            Lang::It => "it",
            Lang::Ja => "ja",
            Lang::PtBr => "pt-br",
            Lang::Zh => "cmn",
        }
    }

    /// The first letter of the Kokoro voices of this language (`p` in
    /// `pf_dora`). The second letter is the gender.
    fn kokoro_letter(self) -> char {
        match self {
            Lang::EnUs => 'a',
            Lang::EnGb => 'b',
            Lang::Es => 'e',
            Lang::Fr => 'f',
            Lang::Hi => 'h',
            Lang::It => 'i',
            Lang::Ja => 'j',
            Lang::PtBr => 'p',
            Lang::Zh => 'z',
        }
    }

    /// The language of a Kokoro voice, from its name (`pf_dora` is pt-BR).
    /// `None` for a name of another shape: the other engines know the language
    /// of their own voices.
    pub fn of_kokoro_voice(voice: &str) -> Option<Lang> {
        let mut chars = voice.chars();
        let (letter, gender, sep) = (chars.next()?, chars.next()?, chars.next()?);
        if !matches!(gender, 'f' | 'm') || sep != '_' {
            return None;
        }
        Lang::ALL.into_iter().find(|l| l.kokoro_letter() == letter)
    }

    /// Whether detection tells the two apart (American and British English
    /// it does not).
    pub fn detected_apart_from(self, other: Lang) -> bool {
        self.lingua() != other.lingua()
    }

    /// The lingua language for detection (both Englishes are one).
    fn lingua(self) -> lingua::Language {
        use lingua::Language as L;
        match self {
            Lang::EnUs | Lang::EnGb => L::English,
            Lang::Es => L::Spanish,
            Lang::Fr => L::French,
            Lang::Hi => L::Hindi,
            Lang::It => L::Italian,
            Lang::Ja => L::Japanese,
            Lang::PtBr => L::Portuguese,
            Lang::Zh => L::Chinese,
        }
    }
}

/// The language of `candidates` that most of `text` is in. A text too short to judge, or in none of
/// them, is in the first one, so put the person's own language there. None without candidates.
pub fn main_language(text: &str, candidates: &[Lang]) -> Option<Lang> {
    let first = *candidates.first()?;
    let mut languages: Vec<lingua::Language> = Vec::new();
    for candidate in candidates {
        if !languages.contains(&candidate.lingua()) {
            languages.push(candidate.lingua());
        }
    }
    if languages.len() < 2 || words::word_count(text) < detect::MIN_WORDS {
        return Some(first);
    }
    let found = lingua::LanguageDetectorBuilder::from_languages(&languages)
        .build()
        .detect_language_of(sample(text));
    candidates
        .iter()
        .copied()
        .find(|candidate| Some(candidate.lingua()) == found)
        .or(Some(first))
}

/// The language `text` is surely in, of all the ones the app reads. None when it is short, or mixed,
/// or could be in two of them.
pub fn certain_language(text: &str) -> Option<Lang> {
    let languages = Lang::ALL.map(Lang::lingua);
    let sample = sample(text);
    let (found, confidence) = lingua::LanguageDetectorBuilder::from_languages(&languages)
        .build()
        .compute_language_confidence_values(sample)
        .into_iter()
        .next()?;
    Lang::ALL
        .into_iter()
        .find(|lang| lang.lingua() == found && confidence >= detect::MIN_CONFIDENCE)
}

fn sample(text: &str) -> &str {
    text.char_indices()
        .nth(DETECTION_CHARS)
        .map_or(text, |(end, _)| &text[..end])
}

/// Enough of a text to know its language.
const DETECTION_CHARS: usize = 2_000;

/// The languages of a read: the main one and, optionally, a second one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadLanguages {
    pub primary: Lang,
    pub secondary: Option<Lang>,
}

impl ReadLanguages {
    pub fn only(primary: Lang) -> Self {
        Self {
            primary,
            secondary: None,
        }
    }

    pub fn pair(primary: Lang, secondary: Lang) -> Self {
        Self {
            primary,
            secondary: Some(secondary),
        }
    }

    /// The languages of the read, main first.
    pub fn all(&self) -> impl Iterator<Item = Lang> {
        std::iter::once(self.primary).chain(self.secondary)
    }
}

/// A run of a chunk in one language. The runs of a chunk, joined, give
/// back the chunk exactly.
#[derive(Clone, PartialEq, Eq)]
pub struct Segment {
    pub text: String,
    pub lang: Lang,
}

impl Segment {
    pub fn new(text: impl Into<String>, lang: Lang) -> Self {
        Self {
            text: text.into(),
            lang,
        }
    }
}

impl fmt::Debug for Segment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Segment")
            .field("text", &Redacted(&self.text))
            .field("lang", &self.lang)
            .finish()
    }
}

/// Voices grouped by language, for every language the app reads, in
/// [`Lang::ALL`] order. Each voice comes with the language its engine gives it,
/// and one without a language is left out.
pub fn group_voices<V>(voices: impl IntoIterator<Item = (Option<Lang>, V)>) -> Vec<(Lang, Vec<V>)> {
    let mut groups: Vec<(Lang, Vec<V>)> = Lang::ALL.map(|lang| (lang, Vec::new())).into();
    for (lang, voice) in voices {
        if let Some((_, group)) = groups.iter_mut().find(|(of, _)| Some(*of) == lang) {
            group.push(voice);
        }
    }
    groups
}
