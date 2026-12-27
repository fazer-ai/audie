use std::ops::Range;

/// A word as the phonemizer gets it.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Unit {
    pub(super) text: String,
    /// Its bytes in the text.
    pub(super) range: Range<usize>,
}

/// A piece of the text.
#[derive(Clone, PartialEq, Eq)]
pub(super) enum Part {
    /// A passage with no punctuation in it.
    Words(Vec<Unit>),
    /// Punctuation, which is not sent to the phonemizer and goes to the model as it is.
    Marks(String),
}

impl Part {
    pub(super) fn words(&self) -> Option<&[Unit]> {
        match self {
            Self::Words(units) => Some(units),
            Self::Marks(_) => None,
        }
    }

    pub(super) fn is_quote_or_bracket(&self) -> bool {
        matches!(self, Self::Marks(marks) if marks.chars().all(is_quote_or_bracket))
    }
}

pub(super) fn joined(units: &[Unit]) -> String {
    let words: Vec<&str> = units.iter().map(|unit| unit.text.as_str()).collect();
    words.join(" ")
}

/// Splits a text at its punctuation. A new line ends a sentence.
pub(super) fn split(text: &str) -> Vec<Part> {
    const MARKS: &str = ".!?,;:\u{2014}\u{2026}\"()\u{201c}\u{201d}";
    let mut splitter = Splitter::default();
    for (at, ch) in text.char_indices() {
        let mark = match ch {
            '\n' | '\r' => Some('.'),
            _ if MARKS.contains(ch) && !joins_digits(text, at, ch) => Some(ch),
            _ => None,
        };
        if let Some(mark) = mark {
            splitter.push_marks(String::from(mark));
        } else if ch.is_whitespace() {
            splitter.end_word();
        } else {
            splitter.push_letter(at, ch);
        }
    }
    splitter.finish()
}

/// Splits English as misaki does: the marks between two passages are one piece, with the spaces
/// around them, and a new line ends a sentence unless a mark before it already pauses.
pub(super) fn split_keeping_spaces(text: &str) -> Vec<Part> {
    const MARKS: &str = ";:,.!?\u{a1}\u{bf}\u{2014}\u{2026}\"\u{ab}\u{bb}\u{201c}\u{201d}()";
    let mut splitter = Splitter::default();
    // Whitespace and marks since the last word.
    let mut gap = String::new();
    for (at, ch) in text.char_indices() {
        // The line feed after it counts for both.
        if ch == '\r' && text[at + 1..].starts_with('\n') {
            continue;
        }
        let is_new_line = matches!(ch, '\n' | '\r');
        if is_new_line && !gap.contains(pauses) {
            gap.push('.');
        } else if MARKS.contains(ch) && !joins_digits(text, at, ch) {
            gap.push(ch);
        } else if ch.is_whitespace() {
            if !gap.ends_with(' ') {
                gap.push(' ');
            }
        } else {
            splitter.close_gap(&mut gap);
            splitter.push_letter(at, ch);
        }
    }
    splitter.close_gap(&mut gap);
    splitter.finish()
}

/// Whether a mark pauses. Quotes and brackets only wrap words.
fn pauses(ch: char) -> bool {
    !ch.is_whitespace() && !is_quote_or_bracket(ch)
}

fn is_quote_or_bracket(ch: char) -> bool {
    matches!(
        ch,
        '"' | '(' | ')' | '\u{ab}' | '\u{bb}' | '\u{201c}' | '\u{201d}'
    )
}

/// Whether the mark at `at` is inside a number, as in `1,000.5`.
fn joins_digits(text: &str, at: usize, mark: char) -> bool {
    let is_digit = |ch: Option<char>| ch.is_some_and(|ch| ch.is_ascii_digit());
    matches!(mark, '.' | ',')
        && is_digit(text[..at].chars().next_back())
        && is_digit(text[at + 1..].chars().next())
}

#[derive(Default)]
struct Splitter {
    parts: Vec<Part>,
    passage: Vec<Unit>,
    word: Option<Unit>,
}

impl Splitter {
    fn push_letter(&mut self, at: usize, ch: char) {
        let word = self.word.get_or_insert_with(|| Unit {
            text: String::new(),
            range: at..at,
        });
        word.text.push(ch);
        word.range.end = at + ch.len_utf8();
    }

    fn end_word(&mut self) {
        self.passage.extend(self.word.take());
    }

    fn end_passage(&mut self) {
        self.end_word();
        if !self.passage.is_empty() {
            let passage = std::mem::take(&mut self.passage);
            self.parts.push(Part::Words(passage));
        }
    }

    fn push_marks(&mut self, marks: String) {
        self.end_passage();
        self.parts.push(Part::Marks(marks));
    }

    /// Ends what is between two words: only a gap with a mark ends the passage too.
    fn close_gap(&mut self, gap: &mut String) {
        let gap = std::mem::take(gap);
        if gap.contains(|ch: char| !ch.is_whitespace()) {
            self.push_marks(gap);
        } else if !gap.is_empty() {
            self.end_word();
        }
    }

    fn finish(mut self) -> Vec<Part> {
        self.end_passage();
        self.parts
    }
}

/// `range` without the quotes and brackets at its ends, which nobody reads aloud. A word made only
/// of them stays whole.
pub(super) fn without_quotes(text: &str, range: Range<usize>) -> Range<usize> {
    let wraps =
        |ch: char| is_quote_or_bracket(ch) || "'\u{2018}\u{2019}[]{}\u{bf}\u{a1}*_".contains(ch);
    let word = &text[range.clone()];
    let inside = word.trim_start_matches(wraps);
    let start = range.end - inside.len();
    let inside = inside.trim_end_matches(wraps);
    if inside.is_empty() {
        range
    } else {
        start..start + inside.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Passages in brackets, marks as they are.
    fn shown(parts: &[Part]) -> String {
        parts
            .iter()
            .map(|part| match part {
                Part::Words(units) => format!("[{}]", joined(units)),
                Part::Marks(marks) => marks.clone(),
            })
            .collect()
    }

    #[test]
    fn a_text_splits_at_its_punctuation() {
        for (text, parts) in [
            ("Oi, mundo. Bom!", "[Oi],[mundo].[Bom]!"),
            (
                "A versão 2.0 fez 1,000 vendas.",
                "[A versão 2.0 fez 1,000 vendas].",
            ),
            ("Vale 2, então", "[Vale 2],[então]"),
            ("um\ndois\u{a0}  três", "[um].[dois três]"),
            ("disse \"sim\"", "[disse]\"[sim]\""),
            ("", ""),
        ] {
            assert_eq!(shown(&split(text)), parts, "{text}");
        }
    }

    #[test]
    fn english_marks_keep_the_spaces_around_them() {
        for (text, parts) in [
            ("Hello, world. Testing!", "[Hello], [world]. [Testing]!"),
            ("Wait \u{2014}\"really\"?", "[Wait] \u{2014}\"[really]\"?"),
            ("Version 2.0 is out.", "[Version 2.0 is out]."),
            ("First line\nsecond line", "[First line].[second line]"),
            ("Done.\n\nNext", "[Done]. [Next]"),
            ("a\r\nb\rc", "[a].[b].[c]"),
            ("First (example)\nNext", "[First] ([example]).[Next]"),
            ("(done.)\nNext", "([done].) [Next]"),
        ] {
            assert_eq!(shown(&split_keeping_spaces(text)), parts, "{text}");
        }
    }

    #[test]
    fn a_word_knows_its_bytes() {
        let text = "Olá, são \"João\".";
        for parts in [split(text), split_keeping_spaces(text)] {
            let words: Vec<&str> = parts
                .iter()
                .filter_map(Part::words)
                .flatten()
                .map(|unit| &text[unit.range.clone()])
                .collect();
            assert_eq!(words, ["Olá", "são", "João"]);
        }
    }

    #[test]
    fn quotes_around_a_word_are_not_marked() {
        for (text, inside) in [
            ("'MEC'", "MEC"),
            ("[\u{2018}É\u{2019}]", "É"),
            ("d'água", "d'água"),
            ("''", "''"),
        ] {
            assert_eq!(&text[without_quotes(text, 0..text.len())], inside);
        }
    }
}
