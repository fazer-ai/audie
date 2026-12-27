//! Fits dictated text to the place it goes to.

use crate::cleanup::{capitalize_first, is_common_word};
use crate::script::is_unspaced;

/// The text on each side of the cursor, or of the selection the dictation replaces. A few words of
/// each are enough.
///
/// No `Debug`: it is what the person has on the screen.
#[derive(Clone, Copy)]
pub struct Surroundings<'a> {
    pub before: &'a str,
    pub after: &'a str,
}

/// `text` ready to insert.
///
/// With `around` known:
/// - a space goes before it when it would stick to a word, and after it when a word follows;
/// - it starts with a capital where a sentence starts, and in the middle of one an everyday
///   Portuguese word loses the capital the model gave it. Names, acronyms and words with their own
///   spelling, like `iPhone` or `fazer.ai`, stay as they are.
///
/// `None` is for an app that does not say what is around the cursor, and leaves the text as it is.
/// `trailing_space` always ends it with a space, unless one or a punctuation mark already follows.
#[must_use]
pub fn fit(text: &str, around: Option<Surroundings<'_>>, trailing_space: bool) -> String {
    let text = text.trim();
    let (Some(first), Some(last)) = (text.chars().next(), text.chars().next_back()) else {
        return String::new();
    };
    let Some(Surroundings { before, after }) = around else {
        let space = if trailing_space { " " } else { "" };
        return format!("{text}{space}");
    };

    let mut fitted = String::with_capacity(text.len() + 2);
    if needs_space_before(before, first) {
        fitted.push(' ');
    }
    match place(before) {
        Place::SentenceStart if !has_own_spelling(first_word(text)) => {
            fitted.push_str(&capitalize_first(text));
        }
        Place::MidSentence if starts_with_model_capital(text) => {
            fitted.extend(first.to_lowercase());
            fitted.push_str(&text[first.len_utf8()..]);
        }
        Place::SentenceStart | Place::MidSentence | Place::Unclear => fitted.push_str(text),
    }
    let sticks = match after.chars().next() {
        Some(next) if next.is_whitespace() || closes(next) => false,
        Some(next) => {
            trailing_space || next.is_alphanumeric() && !is_unspaced(next) && !is_unspaced(last)
        }
        None => trailing_space,
    };
    if sticks {
        fitted.push(' ');
    }
    fitted
}

#[derive(Clone, Copy, PartialEq)]
enum Place {
    SentenceStart,
    MidSentence,
    /// After an ellipsis or a colon, where both are right.
    Unclear,
}

fn place(before: &str) -> Place {
    let line = before.trim_end_matches(|c: char| c.is_whitespace() && c != '\n');
    if line.is_empty() || line.ends_with('\n') {
        return Place::SentenceStart;
    }
    // In `Ele disse "oi." ` the period inside the quotes still ends the sentence.
    let sentence = line.trim_end_matches(|c| is_quote(c) || matches!(c, ')' | ']'));
    if sentence.ends_with("...") {
        return Place::Unclear;
    }
    match sentence.chars().next_back() {
        None => Place::SentenceStart,
        Some('.' | '!' | '?' | '。' | '！' | '？') => Place::SentenceStart,
        Some('…' | ':') => Place::Unclear,
        // A list item, a heading or a quoted line, with nothing written in it yet.
        Some(_) if !after_last_line_break(sentence).contains(char::is_alphanumeric) => {
            Place::SentenceStart
        }
        Some(_) => Place::MidSentence,
    }
}

fn after_last_line_break(text: &str) -> &str {
    text.rsplit('\n').next().unwrap_or(text)
}

fn needs_space_before(before: &str, first: char) -> bool {
    let Some(last) = before.chars().next_back() else {
        return false;
    };
    if last.is_whitespace() || closes(first) || is_unspaced(last) || is_unspaced(first) {
        return false;
    }
    if matches!(last, '"' | '\'') {
        // A straight quote opens when nothing is right before it, and closes otherwise.
        let quoted = &before[..before.len() - last.len_utf8()];
        return quoted
            .chars()
            .next_back()
            .is_some_and(|c| !c.is_whitespace() && !opens(c));
    }
    !opens(last)
}

/// Marks that stick to what comes after them.
fn opens(c: char) -> bool {
    matches!(
        c,
        '(' | '['
            | '{'
            | '<'
            | '«'
            | '“'
            | '‘'
            | '¿'
            | '¡'
            | '/'
            | '\\'
            | '@'
            | '#'
            | '$'
            | '-'
            | '_'
            | '='
    )
}

/// Marks that stick to what comes before them.
fn closes(c: char) -> bool {
    matches!(
        c,
        '.' | ',' | ';' | ':' | '!' | '?' | '…' | ')' | ']' | '}' | '»' | '”' | '’' | '%'
    )
}

fn is_quote(c: char) -> bool {
    matches!(c, '"' | '\'' | '”' | '’' | '»')
}

fn first_word(text: &str) -> &str {
    text.split_whitespace().next().unwrap_or(text)
}

/// "iPhone", "fazer.ai", "x86": the writer chose every character.
fn has_own_spelling(word: &str) -> bool {
    let word = word.trim_matches(|c: char| !c.is_alphanumeric());
    word.chars()
        .skip(1)
        .any(|c| c.is_uppercase() || c.is_numeric() || matches!(c, '.' | '@' | '/' | '_'))
}

/// Whether `text` is written with a capital only because the model thought a sentence started.
fn starts_with_model_capital(text: &str) -> bool {
    let mut words = text.split_whitespace();
    let Some(first) = words.next() else {
        return false;
    };
    let bare = first.trim_end_matches(|c: char| !c.is_alphanumeric());
    // "São Paulo", "Nova York": an everyday word that starts a name.
    let starts_name = bare.len() == first.len()
        && words
            .next()
            .is_some_and(|word| word.starts_with(char::is_uppercase));
    bare.starts_with(char::is_uppercase)
        && !has_own_spelling(bare)
        && !starts_name
        && is_common_word(bare)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(before: &str, text: &str, after: &str) -> String {
        fit(text, Some(Surroundings { before, after }), false)
    }

    #[test]
    fn a_space_goes_only_where_the_text_would_stick() {
        for (before, text, fitted) in [
            ("ontem", "fui lá", " fui lá"),
            ("ontem ", "fui lá", "fui lá"),
            ("ontem,", "fui lá", " fui lá"),
            ("ontem (", "fui lá", "fui lá"),
            ("ontem", ", fui lá", ", fui lá"),
            ("ele disse \"", "oi", "oi"),
            ("ele disse (\"", "oi", "oi"),
            ("ele disse \"oi\"", "ontem", " ontem"),
            ("fale com @", "fulano", "fulano"),
            ("今天", "天气", "天气"),
        ] {
            assert_eq!(at(before, text, ""), fitted, "after {before:?}");
        }
    }

    #[test]
    fn a_word_after_the_cursor_gets_its_space() {
        assert_eq!(at("Eu ", "fui lá", "ontem"), "fui lá ");
        assert_eq!(at("Eu ", "fui lá", " ontem"), "fui lá");
        assert_eq!(at("Eu ", "fui lá", ". Ontem"), "fui lá");
        assert_eq!(at("今天 ", "天气", "很好"), "天气");
    }

    #[test]
    fn a_sentence_starts_with_a_capital() {
        for before in [
            "",
            "Oi. ",
            "Oi! ",
            "Oi?\n",
            "linha\n",
            "\n  ",
            "Ele disse \"oi.\" ",
            "- ",
            "a\n- ",
        ] {
            assert_eq!(at(before, "água", ""), "Água", "after {before:?}");
        }
        for word in ["iPhone novo", "fazer.ai cresce", "gabi@example.com"] {
            assert_eq!(at("", word, ""), word);
        }
    }

    #[test]
    fn the_middle_of_a_sentence_loses_only_a_capital_of_the_model() {
        for (text, fitted) in [
            ("Eu fui lá.", "eu fui lá."),
            ("É isso", "é isso"),
            ("A gente foi", "a gente foi"),
            ("São Paulo é grande", "São Paulo é grande"),
            ("Kanban novo", "Kanban novo"),
            ("Marina chegou", "Marina chegou"),
            ("NÃO vai", "NÃO vai"),
        ] {
            assert_eq!(at("ontem ", text, ""), fitted);
        }
        for before in ["bem... ", "bem… ", "assim: "] {
            assert_eq!(at(before, "Eu fui", ""), "Eu fui");
            assert_eq!(at(before, "eu fui", ""), "eu fui");
        }
    }

    #[test]
    fn the_trailing_space_is_not_doubled() {
        let with_space = |after| {
            let around = Surroundings { before: "", after };
            fit("Oi", Some(around), true)
        };
        assert_eq!(with_space(""), "Oi ");
        assert_eq!(with_space("(x"), "Oi ");
        assert_eq!(with_space(" x"), "Oi");
        assert_eq!(with_space(", x"), "Oi");
    }

    #[test]
    fn unknown_surroundings_leave_the_text_as_it_is() {
        assert_eq!(fit(" eu fui \n", None, false), "eu fui");
        assert_eq!(fit("eu fui", None, true), "eu fui ");
        assert_eq!(fit("  ", None, true), "");
    }
}
