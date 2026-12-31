//! From the lines found in a picture to a text that can be read aloud.
//!
//! A picture breaks a sentence wherever its column ends. Read as they come, the lines would have a
//! pause in the middle of the sentences, and none between a title and what follows it.

use audie_user_text::UserText;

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
/// What comes after a hyphen that is of the word, and not of the end of the line.
const PRONOUNS: [&str; 18] = [
    "a", "as", "la", "las", "lhe", "lhes", "lo", "los", "me", "na", "nas", "no", "nos", "o", "os",
    "se", "te", "vos",
];

enum Join {
    /// The end of the line cut a word in two.
    Word,
    /// The same, at a hyphen the word has.
    Hyphen,
    Space,
    Line,
    Paragraph,
}

/// The text of `lines`, which come in reading order.
#[must_use]
pub fn text_of(lines: &[Line]) -> UserText {
    let mut text = String::new();
    let mut before: Option<&Line> = None;
    for line in lines {
        let (written, is_item) = item(line.text.expose().trim());
        if written.is_empty() {
            continue;
        }
        if let Some(before) = before {
            match join(before, line, &text, written, is_item) {
                Join::Word => {
                    text.pop();
                }
                Join::Hyphen => {}
                Join::Space => text.push(' '),
                Join::Line => text.push('\n'),
                Join::Paragraph => text.push_str("\n\n"),
            }
        }
        if is_item {
            text.push_str("- ");
        }
        text.push_str(written);
        before = Some(line);
    }
    UserText::new(text)
}

/// Without the mark of a list, which is a drawing in the picture and has no sound.
fn item(text: &str) -> (&str, bool) {
    match text.strip_prefix(['•', '●', '◦', '▪', '‣', '·']) {
        Some(rest) => (rest.trim_start(), true),
        None => (text, false),
    }
}

fn join(before: &Line, line: &Line, text: &str, next: &str, is_item: bool) -> Join {
    if is_item {
        return Join::Line;
    }
    let (small, large) = (
        before.height.min(line.height),
        before.height.max(line.height),
    );
    let is_beside = line.top + line.height / 2.0 < before.bottom()
        && line.top + line.height / 2.0 > before.top
        && line.left >= before.left;
    if is_beside {
        return if line.left - before.right() < small * WORD_GAP {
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
        return if word.is_some_and(|word| PRONOUNS.contains(&word)) {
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
