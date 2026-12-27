use std::collections::VecDeque;

use super::*;
use Language::{AmericanEnglish, BrazilianPortuguese};

/// Answers with what each call was told to, and keeps what it was asked.
struct Scripted {
    answers: VecDeque<Vec<&'static str>>,
    asked: Vec<Vec<String>>,
}

impl Scripted {
    fn new(answers: &[&[&'static str]]) -> Self {
        Self {
            answers: answers.iter().map(|lines| lines.to_vec()).collect(),
            asked: Vec::new(),
        }
    }
}

impl Phonemizer for Scripted {
    fn ipa(&mut self, _: Language, segments: &[&str]) -> Result<Vec<String>, PhonemizerError> {
        self.asked
            .push(segments.iter().map(|s| (*s).to_owned()).collect());
        let answer = self.answers.pop_front();
        let answer = answer.ok_or_else(|| PhonemizerError::Stopped {
            detail: "nothing left to say".into(),
        })?;
        Ok(answer.into_iter().map(str::to_owned).collect())
    }
}

fn phonemes(
    text: &str,
    language: Language,
    style: Style,
    answers: &[&[&'static str]],
) -> (Phonemes, Vec<Vec<String>>) {
    let mut phonemizer = Scripted::new(answers);
    let phonemes = phonemize(text, language, style, &mut phonemizer).unwrap();
    (phonemes, phonemizer.asked)
}

fn ids(symbols: &str) -> Vec<i64> {
    symbols.chars().filter_map(vocab::id).collect()
}

fn token_ids(phonemes: &Phonemes) -> Vec<i64> {
    phonemes.tokens.iter().map(|token| token.id).collect()
}

/// Checks the words marked and the phonemes each one got.
fn assert_words(text: &str, phonemes: &Phonemes, expected: &[(&str, &str)]) {
    let words: Vec<&str> = phonemes.words.iter().map(|r| &text[r.clone()]).collect();
    let written: Vec<&str> = expected.iter().map(|(word, _)| *word).collect();
    assert_eq!(words, written);
    for (at, (word, symbols)) in expected.iter().enumerate() {
        let of_word = phonemes.tokens.iter().filter(|t| t.word == Some(at));
        let got: Vec<i64> = of_word.map(|token| token.id).collect();
        assert_eq!(got, ids(symbols), "{word}");
    }
}

#[test]
fn each_word_gets_its_phonemes_in_one_call() {
    let text = "Olá, mundo  bonito.";
    let answers: &[&[&str]] = &[&["olˈa", "mˈundʊ bonˈitʊ"]];
    let (got, asked) = phonemes(text, BrazilianPortuguese, Style::Plain, answers);
    assert_eq!(asked, [["Olá", "mundo bonito"]]);
    assert_words(
        text,
        &got,
        &[("Olá", "olˈa"), ("mundo", "mˈundʊ"), ("bonito", "bonˈitʊ")],
    );
    assert_eq!(token_ids(&got), ids("olˈa,mˈundʊ bonˈitʊ."));
}

#[test]
fn only_passages_that_do_not_pair_are_asked_word_by_word() {
    let text = "Em 2026 vamos, e 10 km.";
    let answers: &[&[&str]] = &[
        &["ej dˈojs mˈiw i vˈintʃi vˈɐmʊs", "i dˈɛs kilˈomeʈɾʊs"],
        &["ej", "dˈojs mˈiw i vˈintʃi", "vˈɐmʊs"],
    ];
    let (got, asked) = phonemes(text, BrazilianPortuguese, Style::Plain, answers);
    assert_eq!(asked[1], ["Em", "2026", "vamos"]);
    assert_words(
        text,
        &got,
        &[
            ("Em", "ej"),
            ("2026", "dˈojsmˈiwivˈintʃi"),
            ("vamos", "vˈɐmʊs"),
            ("e", "i"),
            ("10", "dˈɛs"),
            ("km", "kilˈomeʈɾʊs"),
        ],
    );
}

#[test]
fn a_failed_second_call_marks_the_passage_as_one_and_still_speaks_it() {
    let text = "Vi 2026 coisas. Fim";
    let answers: &[&[&str]] = &[&["vˈi dˈojs mˈiw kˈojzɐs", "fˈiŋ"]];
    let (got, _) = phonemes(text, BrazilianPortuguese, Style::Plain, answers);
    assert_eq!(token_ids(&got), ids("vˈi dˈojs mˈiw kˈojzɐs.fˈiŋ"));
    let words: Vec<&str> = got.words.iter().map(|r| &text[r.clone()]).collect();
    assert_eq!(words, ["Vi 2026 coisas", "Fim"]);
}

#[test]
fn english_is_written_as_misaki_with_the_spaces_around_marks() {
    let text = " In 2026, he paid \"$3.50\". ";
    let answers: &[&[&str]] = &[
        &["ɪn twˈɛnti sˈɪks", "hiː pˈe^ɪd", "θɹˈiː dˈɑːlɚz"],
        &["ɪn", "twˈɛnti sˈɪks", "θɹˈiː dˈɑːlɚz"],
    ];
    let (got, asked) = phonemes(text, AmericanEnglish, Style::Plain, answers);
    assert_eq!(asked[0], ["In 2026", "he paid", "$3.50"]);
    assert_words(
        text,
        &got,
        &[
            ("In", "ɪn"),
            ("2026", "twˈɛntisˈɪks"),
            ("he", "hi"),
            ("paid", "pˈAd"),
            ("$3.50", "θɹˈidˈɑləɹz"),
        ],
    );
    let whole = "ɪn twˈɛnti sˈɪks, hi pˈAd \"θɹˈi dˈɑləɹz\".";
    assert_eq!(token_ids(&got), ids(whole));
}

#[test]
fn a_tuned_model_gets_no_quotes_and_the_words_respelled() {
    let text = "Livros, et cetera, e \"o 'MEC'\"";
    let answers: &[&[&str]] = &[&["lˈivɾʊs", "etesˈɛteɾæ", "ˈi", "ʊ mˈɛki"]];
    let (got, asked) = phonemes(text, BrazilianPortuguese, Style::Tied, answers);
    assert_eq!(asked, [["Livros", "etecétera", "i", "o 'méqui'"]]);
    assert_words(
        text,
        &got,
        &[
            ("Livros", "lˈivɾʊs"),
            ("et cetera", "etesˈɛteɾæ"),
            ("e", "ˈi"),
            ("o", "ʊ"),
            ("MEC", "mˈɛki"),
        ],
    );
    assert_eq!(token_ids(&got), ids("lˈivɾʊs, etesˈɛteɾæ, ˈi ʊ mˈɛki"));
}

#[test]
fn only_portuguese_is_respelled() {
    let (_, asked) = phonemes("byte", Language::Spanish, Style::Tied, &[&["bˈite"]]);
    assert_eq!(asked, [["byte"]]);
}

#[test]
fn a_text_with_nothing_to_say_asks_nothing() {
    for text in ["", "  \n", "...", "\u{201c}\u{201d}"] {
        for language in [AmericanEnglish, BrazilianPortuguese] {
            let (got, asked) = phonemes(text, language, Style::Tied, &[]);
            assert_eq!(got, Phonemes::default(), "{text:?}");
            assert!(asked.is_empty(), "{text:?}");
        }
    }
    // What the phonemizer has no sound for.
    let (got, _) = phonemes(
        "\u{1f389}!",
        BrazilianPortuguese,
        Style::Plain,
        &[&[""], &[""]],
    );
    assert_eq!(got, Phonemes::default());
}

#[test]
fn an_answer_missing_is_an_error() {
    let mut phonemizer = Scripted::new(&[&["olˈa"]]);
    let got = phonemize("a, b", BrazilianPortuguese, Style::Plain, &mut phonemizer);
    assert!(matches!(got, Err(PhonemizerError::Stopped { .. })));
}
