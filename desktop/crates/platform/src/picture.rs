//! From the lines found in a picture to a text that can be read aloud.
//!
//! A picture breaks a sentence wherever its column ends. Read as they come, the lines would have a
//! pause in the middle of the sentences, and none between a title and what follows it.

use std::fmt;
use std::ops::Range;

use audie_user_text::UserText;

use crate::table::{Table, tables};

/// A line of text, and where it is. The unit is any, the same in both directions, and `top` grows
/// down.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub text: UserText,
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    /// Where its words are, in order. One that is not sure is left out.
    pub words: Vec<Word>,
}

/// A word of a text, and where it is in the picture.
#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    /// In bytes of the text of a [`Line`], and in UTF-16 units of the whole text in a [`Picture`].
    pub range: Range<usize>,
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

/// The part of the screen a text was read from, to mark its words where they are. It is only in
/// memory, for as long as the reading.
#[derive(Clone, PartialEq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    /// Red, green, blue and alpha, a byte each, from the top left.
    pub pixels: Vec<u8>,
    pub words: Vec<Word>,
}

/// What is on the screen of a person never shows in a log.
impl fmt::Debug for Picture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Picture({} x {})", self.width, self.height)
    }
}

impl Line {
    fn right(&self) -> f64 {
        self.left + self.width
    }

    fn bottom(&self) -> f64 {
        self.top + self.height
    }
}

/// Between two lines of a paragraph there is less than this, in heights of a line.
const PARAGRAPH_GAP: f64 = 0.8;
/// Letters this much larger are of a title. The height of a line changes with the letters in it, so
/// less than this says nothing.
const OTHER_SIZE: f64 = 1.5;
/// Between two words there is less than this, in heights of a line.
const WORD_GAP: f64 = 1.0;
enum Join {
    /// The end of the line cut a word in two.
    Word,
    /// The same, at a hyphen the word has.
    Hyphen,
    Space,
    Line,
    Paragraph,
}

/// A text as it is written, with the words whose place is known.
#[derive(Default)]
pub(crate) struct Written {
    pub text: String,
    /// In bytes of `text`.
    pub words: Vec<Word>,
}

impl Written {
    pub(crate) fn push(&mut self, other: Self) {
        let start = self.text.len();
        self.text.push_str(&other.text);
        self.words.extend(other.words.into_iter().map(|word| Word {
            range: word.range.start + start..word.range.end + start,
            ..word
        }));
    }

    /// The part of a line in `range`.
    fn of(line: &Line, range: &Range<usize>) -> Self {
        Self {
            text: line.text.expose()[range.clone()].to_owned(),
            words: within(&line.words, range),
        }
    }

    /// In one line, with one space between its words.
    pub(crate) fn in_one_line(&self) -> Self {
        let mut line = Self::default();
        for word in self.text.split_whitespace() {
            if !line.text.is_empty() {
                line.text.push(' ');
            }
            let start = word.as_ptr() as usize - self.text.as_ptr() as usize;
            line.push(Self {
                text: word.to_owned(),
                words: within(&self.words, &(start..start + word.len())),
            });
        }
        line
    }
}

/// The words that are whole in `range`, counted from its start.
fn within(words: &[Word], range: &Range<usize>) -> Vec<Word> {
    words
        .iter()
        .filter(|word| range.start <= word.range.start && word.range.end <= range.end)
        .map(|word| Word {
            range: word.range.start - range.start..word.range.end - range.start,
            ..word.clone()
        })
        .collect()
}

/// The text of `lines`, which come in reading order. A table has a line for each row, and a tab
/// between the cells.
#[must_use]
pub fn text_of(lines: &[Line]) -> UserText {
    UserText::new(text_of_page(lines, &tables(lines)).text)
}

/// The same text, and where its words are in it, in UTF-16 units. A word that the end of a line cut
/// in two is in two places, and is left out.
#[must_use]
pub fn words_of(lines: &[Line]) -> (UserText, Vec<Word>) {
    let Written { text, mut words } = text_of_page(lines, &tables(lines));
    let (mut bytes, mut units) = (0, 0);
    let mut unit_at = |byte: usize| {
        // The words come in the order of the text.
        units += text[bytes..byte].encode_utf16().count();
        bytes = byte;
        units
    };
    for word in &mut words {
        word.range = unit_at(word.range.start)..unit_at(word.range.end);
    }
    (UserText::new(text), words)
}

/// Each of `tables` goes where the first of its lines is.
pub(crate) fn text_of_page(lines: &[Line], tables: &[Table]) -> Written {
    let mut page = Written::default();
    let mut before: Option<&Line> = None;
    let mut is_cell = false;
    for (at, line) in lines.iter().enumerate() {
        if let Some(table) = tables
            .iter()
            .find(|table| table.lines.binary_search(&at).is_ok())
        {
            if table.lines.first() == Some(&at) {
                if !page.text.is_empty() {
                    page.text.push_str("\n\n");
                }
                page.push(table.written(lines));
            }
            before = None;
            continue;
        }
        let whole = line.text.expose();
        let (written, is_item) = item(whole.trim());
        if written.is_empty() {
            continue;
        }
        let start = written.as_ptr() as usize - whole.as_ptr() as usize;
        let mut words = Written::of(line, &(start..start + written.len()));
        if let Some(before) = before {
            let is_next_row = is_cell && line.left < before.left && !is_beside(before, line);
            is_cell = is_beside(before, line) && !is_near(before, line);
            let join = if is_next_row {
                Join::Paragraph
            } else {
                join(before, line, &page.text, written, is_item)
            };
            match join {
                Join::Word | Join::Hyphen => {
                    let end = page.text.len();
                    page.words.retain(|word| word.range.end < end);
                    words.words.retain(|word| word.range.start > 0);
                    if matches!(join, Join::Word) {
                        page.text.pop();
                    }
                }
                Join::Space => page.text.push(' '),
                Join::Line => page.text.push('\n'),
                Join::Paragraph => page.text.push_str("\n\n"),
            }
        }
        // After a table.
        if before.is_none() && !page.text.is_empty() {
            page.text.push_str("\n\n");
        }
        if is_item && !starts_with_number(written) {
            page.text.push_str("- ");
        }
        page.push(words);
        before = Some(line);
    }
    page
}

/// Without the mark of a list, which is a drawing in the picture and has no sound. A number stays.
fn item(text: &str) -> (&str, bool) {
    if let Some(rest) = text.strip_prefix(['•', '●', '◦', '▪', '‣', '·']) {
        return (rest.trim_start(), true);
    }
    match text.strip_prefix("- ").or_else(|| text.strip_prefix("– ")) {
        Some(rest) => (rest.trim_start(), true),
        None => (text, starts_with_number(text)),
    }
}

/// "1. " or "1) ", with up to two digits: a year may end a sentence at the start of a line.
fn starts_with_number(text: &str) -> bool {
    let rest = text.trim_start_matches(|c: char| c.is_ascii_digit());
    (1..=2).contains(&(text.len() - rest.len()))
        && (rest.starts_with(". ") || rest.starts_with(") "))
}

fn is_beside(before: &Line, line: &Line) -> bool {
    line.top + line.height / 2.0 < before.bottom()
        && line.top + line.height / 2.0 > before.top
        && line.left >= before.left
}

/// Close enough to be the next word of the same line.
fn is_near(before: &Line, line: &Line) -> bool {
    line.left - before.right() < before.height.min(line.height) * WORD_GAP
}

fn join(before: &Line, line: &Line, text: &str, next: &str, is_item: bool) -> Join {
    if is_item {
        return Join::Line;
    }
    let (small, large) = (
        before.height.min(line.height),
        before.height.max(line.height),
    );
    if is_beside(before, line) {
        return if is_near(before, line) {
            Join::Space
        } else {
            Join::Paragraph
        };
    }
    if large > small * OTHER_SIZE {
        return Join::Paragraph;
    }
    let goes_on = next.starts_with(char::is_lowercase);
    if goes_on && is_cut(text) {
        let word = next.split(|c: char| !c.is_alphabetic()).next();
        return if word.is_some_and(|word| is_pronoun(text, word)) {
            Join::Hyphen
        } else {
            Join::Word
        };
    }
    // A sentence goes on in the next column, or over lines that are far apart.
    let is_open = !text.ends_with(['.', '!', '?', ':', ';', '…']);
    if goes_on && is_open {
        return Join::Space;
    }
    let gap = line.top - before.bottom();
    if (-small..small * PARAGRAPH_GAP).contains(&gap) {
        Join::Space
    } else {
        Join::Paragraph
    }
}

/// Whether `word`, after the cut at the end of `text`, is a pronoun with a hyphen of its own
/// ("torna-se") and not the last syllable of a word ("sema-na", "clas-se").
fn is_pronoun(text: &str, word: &str) -> bool {
    let start = text.trim_end_matches(['-', '\u{2010}']);
    let start = start
        .rsplit(|c: char| !c.is_alphabetic())
        .next()
        .unwrap_or_default();
    let ends = |letters: &[char]| start.ends_with(letters);
    // A noun with an accent before its last syllable: "análi-se", "hipóte-se".
    let is_noun = start.contains(['á', 'â', 'é', 'ê', 'í', 'ó', 'ô', 'ú']);
    match word {
        "a" | "as" | "o" | "os" => true,
        "lhe" | "lhes" => ends(&['e', 'm', 'r', 'u']),
        "la" | "las" | "lo" | "los" => ends(&['á', 'ê', 'ô', 'í']),
        "na" | "nas" | "no" | "nos" => ends(&['m']),
        "me" | "se" | "te" => {
            start.chars().count() >= 4
                && !is_noun
                && !start.ends_with("or")
                && ends(&['a', 'e', 'u', 'm', 'r'])
        }
        _ => false,
    }
}

/// Ends in a letter and a hyphen.
fn is_cut(text: &str) -> bool {
    let mut end = text.chars().rev();
    matches!(end.next(), Some('-' | '\u{2010}')) && end.next().is_some_and(char::is_alphabetic)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `left`, `top`, `width` and `height`, in thousandths of a page, as Vision gave them.
    fn read(lines: &[(f64, f64, f64, f64, &str)]) -> String {
        let lines: Vec<Line> = lines
            .iter()
            .map(|&(left, top, width, height, text)| Line {
                text: UserText::new(text),
                left,
                top,
                width,
                height,
                words: Vec::new(),
            })
            .collect();
        text_of(&lines).into_exposed()
    }

    #[test]
    fn a_syllable_at_the_end_of_a_line_is_not_a_pronoun() {
        for (first, second, whole) in [
            ("sema-", "na passada", "semana passada"),
            ("clas-", "se média", "classe média"),
            ("deta-", "lhe final", "detalhe final"),
            ("confor-", "me a lei", "conforme a lei"),
            ("análi-", "se de solo", "análise de solo"),
            ("arqui-", "vos novos", "arquivos novos"),
            ("vou dizer-", "lhe hoje", "vou dizer-lhe hoje"),
            ("esco-", "la nova", "escola nova"),
            ("isso torna-", "se claro", "isso torna-se claro"),
            ("vou fazê-", "lo hoje", "vou fazê-lo hoje"),
            ("eles viram-", "no ontem", "eles viram-no ontem"),
        ] {
            let read = read(&[
                (0.0, 0.0, 300.0, 40.0, first),
                (0.0, 50.0, 300.0, 40.0, second),
            ]);
            assert_eq!(read, whole);
        }
    }

    #[test]
    fn rows_and_list_entries_that_are_close_stay_apart() {
        let table = read(&[
            (0.0, 0.0, 100.0, 40.0, "Mesa"),
            (300.0, 0.0, 100.0, 40.0, "4 lugares"),
            (0.0, 60.0, 100.0, 40.0, "Cadeira"),
            (300.0, 60.0, 100.0, 40.0, "Madeira"),
        ]);
        assert_eq!(table, "Mesa\t4 lugares\nCadeira\tMadeira");
        let list = read(&[
            (0.0, 0.0, 300.0, 40.0, "- Rever os preços"),
            (0.0, 50.0, 300.0, 40.0, "- Ligar para o banco"),
            (0.0, 100.0, 300.0, 40.0, "1. Medir a porta"),
            (0.0, 150.0, 300.0, 40.0, "2. Pedir a mesa"),
        ]);
        assert_eq!(
            list,
            "- Rever os preços\n- Ligar para o banco\n1. Medir a porta\n2. Pedir a mesa"
        );
    }

    #[test]
    fn a_page_keeps_its_paragraphs_and_loses_its_lines() {
        let text = read(&[
            (34.0, 115.0, 303.0, 75.0, "Relatório de março"),
            (
                33.0,
                235.0,
                917.0,
                41.0,
                "A equipe apresentou os números de cada região e",
            ),
            (
                32.0,
                296.0,
                549.0,
                40.0,
                "discutiu o orçamento do ano passado.",
            ),
            (33.0, 382.0, 929.0, 51.0, "O Paraná cresceu 12,5%, então o"),
            (
                32.0,
                444.0,
                266.0,
                40.0,
                "time vai repetir a ação em abril.",
            ),
            (53.0, 534.0, 156.0, 45.0, "• Rever os preços"),
            (54.0, 593.0, 388.0, 40.0, "• Ligar para os clientes"),
        ]);
        assert_eq!(
            text,
            "Relatório de março\n\nA equipe apresentou os números de cada região e discutiu o \
             orçamento do ano passado.\n\nO Paraná cresceu 12,5%, então o time vai repetir a ação \
             em abril.\n- Rever os preços\n- Ligar para os clientes"
        );
    }

    #[test]
    fn the_next_column_is_another_paragraph_unless_the_sentence_goes_on() {
        let first = (32.0, 849.0, 103.0, 40.0, "Faltava informação.");
        let second = (526.0, 684.0, 442.0, 40.0, "Na segunda coluna");
        assert_eq!(
            read(&[first, second]),
            "Faltava informação.\n\nNa segunda coluna"
        );
        assert_eq!(
            read(&[
                (32.0, 849.0, 103.0, 40.0, "O projeto começou"),
                (526.0, 684.0, 442.0, 40.0, "em março.")
            ]),
            "O projeto começou em março."
        );
    }

    #[test]
    fn a_word_cut_by_the_end_of_the_line_is_whole_again() {
        let pair = |first, second| {
            read(&[
                (0.0, 0.0, 400.0, 40.0, first),
                (0.0, 60.0, 400.0, 40.0, second),
            ])
        };
        assert_eq!(
            pair("clientes novos che-", "gando"),
            "clientes novos chegando"
        );
        assert_eq!(pair("Ele disse-", "me que sim"), "Ele disse-me que sim");
        assert_eq!(pair("de 10 -", "talvez 12"), "de 10 - talvez 12");
    }

    #[test]
    fn what_is_side_by_side_is_told_apart_by_the_space_between() {
        let cell = |left, text| (left, 0.0, 100.0, 40.0, text);
        assert_eq!(
            read(&[cell(0.0, "Mesa"), cell(300.0, "4 lugares")]),
            "Mesa\n\n4 lugares"
        );
        assert_eq!(read(&[cell(0.0, "Bom"), cell(110.0, "dia")]), "Bom dia");
    }

    #[test]
    fn a_picture_with_nothing_written_has_no_text() {
        assert_eq!(read(&[]), "");
        assert_eq!(read(&[(0.0, 0.0, 9.0, 9.0, "•")]), "");
    }

    /// A line whose words are as wide as their letters, ten to each.
    fn line(left: f64, top: f64, text: &str) -> Line {
        let words = text.split_whitespace().map(|word| {
            let start = word.as_ptr() as usize - text.as_ptr() as usize;
            let before = text[..start].chars().count() as f64;
            Word {
                range: start..start + word.len(),
                left: left + before * 10.0,
                top,
                width: word.chars().count() as f64 * 10.0,
                height: 20.0,
            }
        });
        Line {
            text: UserText::new(text),
            left,
            top,
            width: text.chars().count() as f64 * 10.0,
            height: 20.0,
            words: words.collect(),
        }
    }

    /// Each word with a place, as the text has it, and the place.
    fn places(lines: &[Line]) -> Vec<(String, f64, f64)> {
        let (text, words) = words_of(lines);
        assert_eq!(text, text_of(lines));
        let units: Vec<u16> = text.expose().encode_utf16().collect();
        words
            .iter()
            .map(|word| {
                let word_text = String::from_utf16(&units[word.range.clone()]);
                (word_text.expect("whole letters"), word.left, word.top)
            })
            .collect()
    }

    fn place(text: &str, left: f64, top: f64) -> (String, f64, f64) {
        (text.to_owned(), left, top)
    }

    #[test]
    fn each_word_keeps_its_place_in_the_text() {
        let found = places(&[line(0.0, 0.0, "• Ação 😀 boa"), line(0.0, 25.0, "sem fim")]);
        assert_eq!(
            found,
            [
                place("Ação", 20.0, 0.0),
                place("😀", 70.0, 0.0),
                place("boa", 90.0, 0.0),
                place("sem", 0.0, 25.0),
                place("fim", 40.0, 25.0),
            ]
        );
    }

    #[test]
    fn a_word_in_two_lines_has_no_place() {
        let joined = places(&[line(0.0, 0.0, "foi che-"), line(0.0, 25.0, "gando hoje")]);
        assert_eq!(joined, [place("foi", 0.0, 0.0), place("hoje", 60.0, 25.0)]);
        let hyphen = places(&[line(0.0, 0.0, "Ele disse-"), line(0.0, 25.0, "me que")]);
        assert_eq!(hyphen, [place("Ele", 0.0, 0.0), place("que", 30.0, 25.0)]);
    }

    #[test]
    fn the_words_of_a_table_keep_their_places_row_by_row() {
        // One column after the other, as they are often found.
        let found = places(&[
            line(0.0, 0.0, "Mesa"),
            line(0.0, 60.0, "Cadeira"),
            line(300.0, 0.0, "4 lugares"),
            line(300.0, 60.0, "Madeira"),
        ]);
        assert_eq!(
            found,
            [
                place("Mesa", 0.0, 0.0),
                place("4", 300.0, 0.0),
                place("lugares", 320.0, 0.0),
                place("Cadeira", 0.0, 60.0),
                place("Madeira", 300.0, 60.0),
            ]
        );
    }

    #[test]
    fn a_picture_does_not_show_in_a_log() {
        let picture = Picture {
            width: 2,
            height: 1,
            pixels: vec![7; 8],
            words: Vec::new(),
        };
        assert_eq!(format!("{picture:?}"), "Picture(2 x 1)");
    }
}
