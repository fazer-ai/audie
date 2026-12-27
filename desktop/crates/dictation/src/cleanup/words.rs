//! Custom words: names and terms the person wants written their way.
//!
//! A term is compared with one or more words of the text, accents and case aside, by edit
//! distance. What keeps ordinary speech from being rewritten is that an everyday word only matches
//! a term that has that same word, accents included: "para" never becomes "Pará", and the "a" in
//! "a noção" is never swallowed by "Noção".

use std::borrow::Cow;
use std::ops::Range;

use strsim::osa_distance;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::decompose_canonical;

use super::{capitalize_first, is_common_word};

/// One letter wrong in six, two in twelve. Shorter terms match when only accents, case, spaces or
/// punctuation differ.
pub const DEFAULT_TOLERANCE: f64 = 0.18;

/// Words of text one term can replace, unless the term itself has more: "Chat G P T" is "ChatGPT".
const MAX_SPLIT: usize = 5;
/// Past this many letters only an equal term matches.
const MAX_FUZZY_LETTERS: usize = 50;

/// Rewrites what sounds like one of `terms` the way that term is written, and leaves the rest of
/// the text untouched, line breaks included.
///
/// `tolerance` is the share of letters that may be wrong, exclusive: 0 accepts only differences of
/// accents, case, spaces and punctuation.
#[must_use]
pub fn apply_custom_words(text: &str, terms: &[String], tolerance: f64) -> String {
    let spellings: Vec<Spelling<'_>> = terms.iter().flat_map(|term| spellings(term)).collect();
    let tokens = tokens(text);
    let mut matches = find_matches(&tokens, &spellings, tolerance);
    // The closest first. Among equals, an exact match takes as many words as it explains and an
    // inexact one as few as it needs, so it does not swallow a neighbour.
    matches.sort_by(|a, b| {
        let by_length = a.words.len().cmp(&b.words.len());
        a.score
            .total_cmp(&b.score)
            .then(if a.score == 0.0 {
                by_length.reverse()
            } else {
                by_length
            })
            .then(a.words.start.cmp(&b.words.start))
    });

    let mut taken = vec![false; tokens.len()];
    matches.retain(|found| {
        let free = !taken[found.words.clone()].contains(&true);
        if free {
            taken[found.words.clone()].fill(true);
        }
        free
    });
    matches.sort_by_key(|found| found.words.start);

    let mut result = String::with_capacity(text.len());
    let mut resume = 0;
    for found in &matches {
        let words = &tokens[found.words.clone()];
        let (Some(first), Some(last)) = (words.first(), words.last()) else {
            continue;
        };
        result.push_str(&text[resume..first.span.start]);
        result.push_str(&with_case_of(
            &text[first.span.start..last.span.end],
            found.term,
        ));
        resume = last.span.end;
    }
    result.push_str(&text[resume..]);
    result
}

/// One way a term may be said: "R&D" is "RD", "R and D" and "R e D".
struct Spelling<'a> {
    term: &'a str,
    key: String,
    letters: usize,
    /// Its words with accents, to compare with everyday words.
    words: Vec<String>,
}

fn spellings(term: &str) -> Vec<Spelling<'_>> {
    // Otherwise a lone "&" would be said "and".
    if !term.contains(char::is_alphanumeric) {
        return Vec::new();
    }
    let mut said: Vec<Cow<'_, str>> = vec![term.into()];
    if term.contains('&') {
        said.extend([" and ", " e "].map(|and| term.replace('&', and).into()));
    }
    said.iter()
        .map(|said| {
            let key = fold(said);
            Spelling {
                term: term.trim(),
                letters: key.chars().count(),
                key,
                words: said
                    .split(|c: char| !c.is_alphanumeric())
                    .filter(|word| !word.is_empty())
                    .map(accented)
                    .collect(),
            }
        })
        .collect()
}

/// A word of the text, without the punctuation around it.
struct Token {
    span: Range<usize>,
    key: String,
    /// Set for an everyday word, with its accents.
    common: Option<String>,
    /// Whether punctuation separates it from the word before.
    after_break: bool,
}

fn tokens(text: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut after_break = false;
    let mut at = 0;
    for chunk in text.split_inclusive(char::is_whitespace) {
        let start = at;
        at += chunk.len();
        let word = chunk.trim_matches(|c: char| !c.is_alphanumeric());
        let Some(offset) = chunk.find(char::is_alphanumeric) else {
            after_break |= !chunk.trim().is_empty();
            continue;
        };
        let span = start + offset..start + offset + word.len();
        tokens.push(Token {
            key: fold(word),
            common: is_common_word(word).then(|| accented(word)),
            after_break: after_break || offset > 0,
            span,
        });
        after_break = !chunk[offset + word.len()..].trim().is_empty();
    }
    tokens
}

struct Match<'a> {
    words: Range<usize>,
    term: &'a str,
    score: f64,
}

fn find_matches<'a>(
    tokens: &[Token],
    spellings: &[Spelling<'a>],
    tolerance: f64,
) -> Vec<Match<'a>> {
    let longest = spellings
        .iter()
        .map(|spelling| spelling.words.len())
        .fold(MAX_SPLIT, usize::max);
    let mut matches = Vec::new();
    for start in 0..tokens.len() {
        let mut key = String::new();
        for end in start..tokens.len().min(start + longest) {
            if end > start && tokens[end].after_break {
                break;
            }
            key.push_str(&tokens[end].key);
            let words = start..end + 1;
            let letters = key.chars().count();
            let best = spellings
                .iter()
                .filter(|spelling| words.len() <= spelling.words.len().max(MAX_SPLIT))
                .filter(|spelling| allows_common_words(spelling, &tokens[words.clone()]))
                .filter_map(|spelling| {
                    let score = difference(&key, letters, spelling, tolerance)?;
                    Some((spelling.term, score))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((term, score)) = best {
                matches.push(Match { words, term, score });
            }
        }
    }
    matches
}

fn allows_common_words(spelling: &Spelling<'_>, words: &[Token]) -> bool {
    words
        .iter()
        .filter_map(|word| word.common.as_ref())
        .all(|common| spelling.words.contains(common))
}

/// The share of letters that differ, `None` when it is too much.
fn difference(key: &str, letters: usize, spelling: &Spelling<'_>, tolerance: f64) -> Option<f64> {
    if key == spelling.key {
        return Some(0.0);
    }
    // One letter means too much where letters are syllables or words.
    let comparable = key.is_ascii() && spelling.key.is_ascii() && letters <= MAX_FUZZY_LETTERS;
    let longest = letters.max(spelling.letters) as f64;
    // The distance is never less than the difference in length.
    if !comparable || letters.abs_diff(spelling.letters) as f64 / longest >= tolerance {
        return None;
    }
    let score = osa_distance(key, &spelling.key) as f64 / longest;
    (score < tolerance).then_some(score)
}

/// Letters and digits only, in lower case, Latin letters without accents.
fn fold(text: &str) -> String {
    let mut folded = String::with_capacity(text.len());
    for c in text.nfc().filter(|c| c.is_alphanumeric()) {
        let mut base = None;
        decompose_canonical(c, |part| {
            base.get_or_insert(part);
        });
        // Outside Latin a mark can make another letter, as in Japanese.
        let letter = base.filter(char::is_ascii).unwrap_or(c);
        folded.extend(letter.to_lowercase());
    }
    folded
}

fn accented(word: &str) -> String {
    word.nfc().flat_map(char::to_lowercase).collect()
}

/// The term as written, except that text all in capitals stays so, and a plain lower case term
/// takes the capital of the word it replaces. "iPhone" and "fazer.ai" keep theirs.
fn with_case_of(original: &str, term: &str) -> String {
    let mut letters = original.chars().filter(|c| c.is_alphabetic());
    let first = letters.next();
    let starts_upper = first.is_some_and(char::is_uppercase);
    let has_more = original.chars().filter(|c| c.is_alphabetic()).count() > 1;
    if has_more && starts_upper && letters.all(char::is_uppercase) {
        term.to_uppercase()
    } else if starts_upper
        && term
            .chars()
            .all(|c| c.is_lowercase() || c.is_whitespace() || c == '-')
    {
        capitalize_first(term)
    } else {
        term.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply_with(text: &str, terms: &[&str], tolerance: f64) -> String {
        let terms: Vec<String> = terms.iter().map(|&term| term.to_owned()).collect();
        apply_custom_words(text, &terms, tolerance)
    }

    fn apply(text: &str, terms: &[&str]) -> String {
        apply_with(text, terms, DEFAULT_TOLERANCE)
    }

    #[test]
    fn accents_case_and_spaces_do_not_matter() {
        for (text, term, corrected) in [
            ("moro em sao paulo.", "São Paulo", "moro em São Paulo."),
            ("moro em São paulo", "São Paulo", "moro em São Paulo"),
            (
                "a empresa noção cresceu",
                "Noção",
                "a empresa Noção cresceu",
            ),
            (
                "a empresa Nocao cresceu",
                "Noção",
                "a empresa Noção cresceu",
            ),
            ("a no\u{63}\u{327}a\u{303}o", "Noção", "a Noção"),
            ("using Mac Book Pro", "MacBook Pro", "using MacBook Pro"),
            ("use Chat G P T for this", "ChatGPT", "use ChatGPT for this"),
            ("use Chat GPT for this", "ChatGPT", "use ChatGPT for this"),
            ("use GPT4 for this", "GPT-4", "use GPT-4 for this"),
            ("o fazer ai lançou", "fazer.ai", "o fazer.ai lançou"),
            (
                "o Banco do brasil sa",
                "Banco do Brasil S.A.",
                "o Banco do Brasil S.A.",
            ),
        ] {
            assert_eq!(apply(text, &[term]), corrected);
        }
    }

    #[test]
    fn a_letter_wrong_in_six_is_forgiven() {
        for (text, term, corrected) in [
            ("abre o kanbam agora", "Kanban", "abre o Kanban agora"),
            ("abre o kabnan agora", "Kanban", "abre o Kanban agora"),
            (
                "fui em são paolo ontem",
                "São Paulo",
                "fui em São Paulo ontem",
            ),
            ("fala com a Rafaela", "Rafaella", "fala com a Rafaella"),
            ("roda no cubernetes", "Kubernetes", "roda no Kubernetes"),
        ] {
            assert_eq!(apply(text, &[term]), corrected);
        }
        assert_eq!(apply("abre o kambam", &["Kanban"]), "abre o kambam");
    }

    #[test]
    fn everyday_portuguese_is_left_alone() {
        let terms = [
            "Pará",
            "Noção",
            "Carlos",
            "Secretária",
            "Marina",
            "Contábil",
            "Canva",
            "Pix",
            "Itaú",
            "Anota",
            "Clara",
            "Sé",
            "fazer.ai",
            "Conta Azul",
            "Vercel",
            "Projects",
            "Caíque",
        ];
        for text in [
            "Isso é para a nação inteira.",
            "Os carros da marinha e a secretaria.",
            "Vou fazer aí com você, se der.",
            "A nota chegou, e a conta azulada também.",
            "Eu quero dizer que ele está aqui para contar a história.",
            "Uma pequena loção, uma ação e a relação.",
            "O projeto é claro: contato, contrato e conta.",
        ] {
            assert_eq!(apply(text, &terms), text);
        }
    }

    #[test]
    fn words_around_a_term_are_not_swallowed() {
        for (text, corrected) in [
            ("a noção e o kanban", "a Noção e o Kanban"),
            ("x kanban y", "x Kanban y"),
            ("kanban - ok", "Kanban - ok"),
            ("mac book pro novo", "MacBook Pro novo"),
        ] {
            let terms = ["Noção", "Kanban", "MacBook", "MacBook Pro"];
            assert_eq!(apply(text, &terms), corrected);
        }
    }

    #[test]
    fn a_higher_tolerance_accepts_more() {
        for (text, terms, corrected) in [
            ("hello world", &["Hello", "World"][..], "Hello World"),
            ("helo wrold", &["hello", "world"], "hello world"),
            (
                "nome è Charge B, che",
                &["ChargeBee"],
                "nome è ChargeBee, che",
            ),
            ("CHARGE B is great", &["ChargeBee"], "CHARGEBEE is great"),
            ("Open AI GPT model", &["OpenAI", "GPT"], "OpenAI GPT model"),
            ("「Handee。」", &["Handy"], "「Handy。」"),
        ] {
            assert_eq!(apply_with(text, terms, 0.5), corrected);
        }
    }

    #[test]
    fn an_ampersand_can_be_said() {
        for text in [
            "mandei ao RD hoje",
            "mandei ao R and D hoje",
            "mandei ao R e D hoje",
        ] {
            assert_eq!(apply(text, &["R&D"]), "mandei ao R&D hoje");
        }
        assert_eq!(apply("send it to R&D", &["R&D"]), "send it to R&D");
    }

    #[test]
    fn punctuation_and_line_breaks_stay() {
        assert_eq!(
            apply("(kanban), ok\n\n  «sao paulo»!", &["Kanban", "São Paulo"]),
            "(Kanban), ok\n\n  «São Paulo»!"
        );
        // A comma separates two words that would otherwise make the term.
        assert_eq!(apply("sao, paulo", &["São Paulo"]), "sao, paulo");
        assert_eq!(apply("sao (paulo)", &["São Paulo"]), "sao (paulo)");
    }

    #[test]
    fn capitals_follow_the_term_and_then_the_text() {
        for (text, term, corrected) in [
            ("KANBAN", "kanban", "KANBAN"),
            ("Quadro. Kanbam novo", "kanban", "Quadro. Kanban novo"),
            ("Fazer ai lançou", "fazer.ai", "fazer.ai lançou"),
            ("I Phone novo", "iPhone", "iPhone novo"),
            ("hello", "HELLO", "HELLO"),
        ] {
            assert_eq!(apply(text, &[term]), corrected);
        }
    }

    #[test]
    fn scripts_without_an_alphabet_match_only_when_equal() {
        assert_eq!(apply_with("你好。", &["你号"], 1.0), "你好。");
        // The mark makes another syllable.
        assert_eq!(apply_with("か", &["が"], 1.0), "か");
    }

    #[test]
    fn nothing_to_apply_changes_nothing() {
        let text = " hello  and e world ";
        assert_eq!(apply(text, &[]), text);
        assert_eq!(apply(text, &["", " & ", "."]), text);
    }
}
