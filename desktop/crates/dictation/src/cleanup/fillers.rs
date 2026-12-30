//! Hesitations: "uh", "ehm" and their cousins in each language.
//!
//! Many hesitations are real words somewhere: "um" is "a" in Portuguese and "at" in German, "ha"
//! is "has" in Spanish. Only sounds that are a word in no language go without knowing the
//! language of the text. The rest wait for it.

use super::capitalize_first;

/// Not words in any language a model writes. Leave out anything that is a word or a unit
/// somewhere, such as "um", "ha", "ah", "eh" and "mm".
const EVERYWHERE: &[&str] = &[
    "uh", "uhm", "umm", "uhh", "uhhh", "ehh", "ehm", "ahm", "hmm", "hm", "mmm", "хм", "ммм",
];

/// Portuguese sounds of hesitation. "Ahã" is not here: it says "yes" as often as it hesitates.
const PORTUGUESE_SOUNDS: &[&str] = &["ahn", "ãh", "ãhn", "éé", "ééé", "éééé", "hum", "humm"];

/// Portuguese words that are only fillers between pauses: "ele foi, tipo, embora", never "um tipo
/// de coisa". Words that also carry meaning between commas ("assim", "então", "bom") stay out.
const PORTUGUESE_MARKERS: &[&str] = &["é", "né", "tipo", "tipo assim", "hã", "sabe"];

/// Which fillers [`remove_fillers`] removes.
///
/// No `Debug`: a list of one's own is what the person wrote.
#[derive(Clone, Default)]
pub enum Fillers {
    /// None.
    Keep,
    /// Sounds that are not words, for the language of the text.
    #[default]
    Sounds,
    /// Also what Portuguese speakers fill pauses with, "né", "tipo" and "é" included. These are
    /// real words, so a person has to ask for it. In other languages it is the same as `Sounds`.
    SoundsAndMarkers,
    /// Exactly these words or expressions, in any language and wherever they appear.
    Only(Vec<String>),
}

#[derive(Clone, Copy, PartialEq)]
enum Place {
    Anywhere,
    /// Not as a question or an exclamation: "Ahn?" asks for something.
    Hesitating,
    /// After a pause in the punctuation and before another.
    BetweenPauses,
}

struct Filler<'a> {
    text: &'a str,
    place: Place,
}

fn sounds_of(language: &str) -> &'static [&'static str] {
    match language {
        "en" => &["um", "ah", "eh"],
        "de" => &["äh", "ähm"],
        "fr" => &["euh"],
        _ => &[],
    }
}

/// `pt` from `pt-BR`, `PT_br` or `pt`.
fn base_language(code: &str) -> String {
    let base = code.split(['-', '_']).next().unwrap_or(code);
    base.to_lowercase()
}

/// Removes hesitations, each with the comma or period after it. One that opened a sentence hands
/// its capital to the word that takes its place.
///
/// `language` is the language of `text`, `None` when unknown. The spaces around a removed word
/// stay, for [`collapse_repeats`](super::collapse_repeats) to tidy.
#[must_use]
pub fn remove_fillers(text: &str, language: Option<&str>, fillers: &Fillers) -> String {
    let language = language.map(base_language);
    let language = language.as_deref().unwrap_or_default();
    let mut list = Vec::new();
    let mut add = |words: &[&'static str], place| {
        list.extend(words.iter().map(|text| Filler { text, place }));
    };
    match fillers {
        Fillers::Keep => {}
        Fillers::Sounds | Fillers::SoundsAndMarkers => {
            add(EVERYWHERE, Place::Anywhere);
            add(sounds_of(language), Place::Anywhere);
            if language == "pt" {
                add(PORTUGUESE_SOUNDS, Place::Hesitating);
                if matches!(fillers, Fillers::SoundsAndMarkers) {
                    add(&["ahã"], Place::Hesitating);
                    add(PORTUGUESE_MARKERS, Place::BetweenPauses);
                }
            }
        }
        Fillers::Only(words) => {
            list = words
                .iter()
                .map(|word| Filler {
                    text: word.trim_matches(|c| !is_word_char(c)),
                    place: Place::Anywhere,
                })
                .filter(|filler| !filler.text.is_empty())
                .collect();
        }
    }
    remove(text, &list)
}

fn remove(text: &str, fillers: &[Filler<'_>]) -> String {
    let mut kept = Kept::default();
    let mut resume = 0;
    let mut previous = None;
    for (start, c) in text.char_indices() {
        let starts_word = is_word_char(c) && !joins_word(text, start, previous);
        previous = Some(c);
        if start < resume || !starts_word {
            continue;
        }
        let end = fillers
            .iter()
            .filter(|filler| {
                filler.place != Place::BetweenPauses || kept.at_pause_with(&text[resume..start])
            })
            .filter_map(|filler| match_filler(&text[start..], filler))
            .max();
        if let Some(length) = end {
            kept.push(&text[resume..start]);
            kept.owes_capital |= c.is_uppercase() && opens_sentence(&kept.text);
            resume = start + length;
        }
    }
    kept.push(&text[resume..]);
    kept.text
}

/// The text that stays, and whether a removed word left its capital to the next one.
#[derive(Default)]
struct Kept {
    text: String,
    owes_capital: bool,
}

impl Kept {
    fn push(&mut self, segment: &str) {
        if self.owes_capital && segment.contains(char::is_alphanumeric) {
            self.text.push_str(&capitalize_first(segment));
            self.owes_capital = false;
        } else {
            self.text.push_str(segment);
        }
    }

    /// Whether a word after `segment` would come right after a pause.
    fn at_pause_with(&self, segment: &str) -> bool {
        [segment, &self.text]
            .iter()
            .find_map(|part| part.trim_end().chars().next_back())
            .is_none_or(|c| matches!(c, ',' | ';' | ':' | '.' | '!' | '?' | '…'))
    }
}

/// How many bytes of `text` the filler at its start takes, punctuation included.
fn match_filler(text: &str, filler: &Filler<'_>) -> Option<usize> {
    let mut rest = text;
    for (index, word) in filler.text.split_whitespace().enumerate() {
        if index > 0 {
            let next = rest.trim_start();
            if next.len() == rest.len() {
                return None;
            }
            rest = next;
        }
        rest = strip_word(rest, word)?;
    }
    if filler.place == Place::Hesitating && rest.starts_with(['?', '!']) {
        return None;
    }
    let after = strip_pause(rest);
    if filler.place == Place::BetweenPauses {
        let paused = rest.len() - after.len();
        // A single period ends the sentence, and a word right before it belongs to it.
        if paused == 0 || (paused == 1 && rest.starts_with('.')) {
            return None;
        }
    }
    Some(text.len() - after.len())
}

/// `text` after the whole word `word`, whatever its case.
fn strip_word<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let end = text
        .char_indices()
        .find(|&(_, c)| !is_word_char(c))
        .map_or(text.len(), |(index, _)| index);
    let (found, rest) = text.split_at(end);
    let mut following = rest.chars();
    let joined =
        following.next().is_some_and(is_joiner) && following.next().is_some_and(is_word_char);
    (!joined && found.to_lowercase() == word.to_lowercase()).then_some(rest)
}

/// `text` after the comma, period or ellipsis at its start, if there is one.
fn strip_pause(text: &str) -> &str {
    text.strip_prefix([',', '…'])
        .unwrap_or_else(|| text.trim_start_matches('.'))
}

fn opens_sentence(before: &str) -> bool {
    before
        .trim_end()
        .chars()
        .next_back()
        .is_none_or(|c| matches!(c, '.' | '!' | '?' | '…'))
}

/// Whether the character at `at` continues a word: "huh" in "uh-huh" is not a word of its own.
fn joins_word(text: &str, at: usize, previous: Option<char>) -> bool {
    let Some(previous) = previous else {
        return false;
    };
    is_word_char(previous)
        || is_joiner(previous)
            && text[..at - previous.len_utf8()]
                .chars()
                .next_back()
                .is_some_and(is_word_char)
}

fn is_joiner(c: char) -> bool {
    matches!(c, '-' | '\'' | '\u{2019}')
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

#[cfg(test)]
mod tests {
    use super::super::collapse_repeats;
    use super::*;

    fn without(text: &str, language: Option<&str>, fillers: &Fillers) -> String {
        collapse_repeats(&remove_fillers(text, language, fillers))
    }

    fn english(text: &str) -> String {
        without(text, Some("en"), &Fillers::Sounds)
    }

    #[test]
    fn sounds_go_in_any_case_with_their_punctuation() {
        for (text, cleaned) in [
            (
                "So uhm I was thinking uh about this",
                "So I was thinking about this",
            ),
            ("UHM this is UH a test", "This is a test"),
            (
                "Well, uhm, I think, uh. that's right",
                "Well, I think, that's right",
            ),
            ("um I think um this is good", "I think this is good"),
            ("So, uh... I think", "So, I think"),
            (
                "This is a completely normal sentence.",
                "This is a completely normal sentence.",
            ),
        ] {
            assert_eq!(english(text), cleaned);
        }
    }

    #[test]
    fn a_removed_opening_hands_over_its_capital() {
        for (text, cleaned) in [
            ("Um, so I think we should.", "So I think we should."),
            ("Um, uh, so I think.", "So I think."),
            ("That works. Um, let me check.", "That works. Let me check."),
            ("He said, Um, not today.", "He said, not today."),
            ("Uhm, água.", "Água."),
        ] {
            assert_eq!(english(text), cleaned);
        }
    }

    #[test]
    fn only_whole_words_are_fillers() {
        for text in [
            "the screw is 5 mm long",
            "uh-huh, it is",
            "a humm_x ehmo",
            "5mmm",
        ] {
            assert_eq!(english(text), text);
        }
    }

    #[test]
    fn um_is_a_word_in_portuguese() {
        let text = "Um gato e um cachorro, um. Um?";
        for language in [Some("pt"), Some("pt-BR"), Some("PT_br"), None, Some("xx")] {
            for fillers in [Fillers::Sounds, Fillers::SoundsAndMarkers] {
                assert_eq!(without(text, language, &fillers), text);
            }
        }
    }

    #[test]
    fn words_of_other_languages_need_that_language() {
        let german = "äh ich glaube ähm das passt um acht";
        assert_eq!(without(german, None, &Fillers::Sounds), german);
        assert_eq!(
            without(german, Some("de"), &Fillers::Sounds),
            "ich glaube das passt um acht"
        );
        assert_eq!(
            without("euh je pense", Some("fr"), &Fillers::Sounds),
            "je pense"
        );
        let spanish = "ha sido un buen día";
        assert_eq!(without(spanish, Some("es"), &Fillers::Sounds), spanish);
    }

    #[test]
    fn without_a_language_only_universal_sounds_go() {
        for (text, cleaned) in [
            (
                "uhh bueno hmm creo que um ha llegado",
                "bueno creo que um ha llegado",
            ),
            ("хм я думаю ммм это работает", "я думаю это работает"),
        ] {
            assert_eq!(without(text, None, &Fillers::Sounds), cleaned);
        }
    }

    #[test]
    fn portuguese_markers_are_off_by_default() {
        let text = "Ele foi, tipo, embora, né, ontem. É, ahn, sei lá.";
        assert_eq!(
            without(text, Some("pt"), &Fillers::default()),
            "Ele foi, tipo, embora, né, ontem. É, sei lá."
        );
        assert_eq!(without(text, None, &Fillers::SoundsAndMarkers), text);
        assert_eq!(
            without(text, Some("pt-BR"), &Fillers::SoundsAndMarkers),
            "Ele foi, embora, ontem. Sei lá."
        );
    }

    #[test]
    fn portuguese_sounds_go_and_the_words_stay() {
        assert_eq!(
            without(
                "Hum, falei com ele, ahn, ontem. Ahã, né?",
                Some("pt-BR"),
                &Fillers::Sounds
            ),
            "Falei com ele, ontem. Ahã, né?"
        );
        for fillers in [Fillers::Sounds, Fillers::SoundsAndMarkers] {
            let question = "Ahn? O que você disse?";
            assert_eq!(without(question, Some("pt"), &fillers), question);
        }
        let english = "They hum a song.";
        assert_eq!(without(english, Some("en"), &Fillers::Sounds), english);
    }

    #[test]
    fn portuguese_markers_go_only_between_pauses() {
        let markers = |text| without(text, Some("pt"), &Fillers::SoundsAndMarkers);
        for text in [
            "Isso é bom e o tipo de letra é outro.",
            "Que tipo, afinal?",
            "Quem sabe, talvez amanhã.",
            "Assim, ficou combinado.",
            "Ficou bom, né?",
            "Ele veio, né. Depois saiu.",
        ] {
            assert_eq!(markers(text), text);
        }
        assert_eq!(markers("Foi, tipo assim, rápido"), "Foi, rápido");
        assert_eq!(markers("É... eu acho que sim"), "Eu acho que sim");
        assert_eq!(markers("Foi, é, né, tipo, isso"), "Foi, isso");
    }

    #[test]
    fn a_list_of_ones_own_replaces_the_built_in_one() {
        let only = |words: &[&str]| Fillers::Only(words.iter().map(|&w| w.to_owned()).collect());
        assert_eq!(
            without(
                "okay so I um right this works",
                Some("en"),
                &only(&["okay", "right"])
            ),
            "so I um this works"
        );
        assert_eq!(
            without("it is, you  know, fine", None, &only(&["You know,"])),
            "it is, fine"
        );
        for fillers in [only(&[]), only(&["", " ,"]), Fillers::Keep] {
            assert_eq!(without("So uhm yes", Some("en"), &fillers), "So uhm yes");
        }
    }
}
