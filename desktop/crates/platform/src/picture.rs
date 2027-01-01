//! From the lines found in a picture to a text that can be read aloud.
//!
//! A picture breaks a sentence wherever its column ends. Read as they come, the lines would have a
//! pause in the middle of the sentences, and none between a title and what follows it.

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

/// The text of `lines`, which come in reading order. A table has a line for each row, and a tab
/// between the cells.
#[must_use]
pub fn text_of(lines: &[Line]) -> UserText {
    text_of_page(lines, &tables(lines))
}

/// Each of `tables` goes where the first of its lines is.
pub(crate) fn text_of_page(lines: &[Line], tables: &[Table]) -> UserText {
    let mut text = String::new();
    let mut before: Option<&Line> = None;
    let mut is_cell = false;
    for (at, line) in lines.iter().enumerate() {
        if let Some(table) = tables
            .iter()
            .find(|table| table.lines.binary_search(&at).is_ok())
        {
            if table.lines.first() == Some(&at) {
                if !text.is_empty() {
                    text.push_str("\n\n");
                }
                text.push_str(&table.text);
            }
            before = None;
            continue;
        }
        let (written, is_item) = item(line.text.expose().trim());
        if written.is_empty() {
            continue;
        }
        if let Some(before) = before {
            let is_next_row = is_cell && line.left < before.left && !is_beside(before, line);
            is_cell = is_beside(before, line) && !is_near(before, line);
            let join = if is_next_row {
                Join::Paragraph
            } else {
                join(before, line, &text, written, is_item)
            };
            match join {
                Join::Word => {
                    text.pop();
                }
                Join::Hyphen => {}
                Join::Space => text.push(' '),
                Join::Line => text.push('\n'),
                Join::Paragraph => text.push_str("\n\n"),
            }
        }
        // After a table.
        if before.is_none() && !text.is_empty() {
            text.push_str("\n\n");
        }
        if is_item && !starts_with_number(written) {
            text.push_str("- ");
        }
        text.push_str(written);
        before = Some(line);
    }
    UserText::new(text)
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
}
