//! Markdown to the text shown and read aloud.
//!
//! The marks go, and what they meant stays in the words and the punctuation: a
//! heading ends in a period, a list keeps its numbers, a fenced code block is only
//! mentioned. An indented one is read: what apps copy is plain text, where that is
//! how lists look.

mod html;
mod inline;
mod renderer;
mod table;
#[cfg(test)]
mod tests;
mod words;

use pulldown_cmark::{Options, Parser};

use renderer::SpeechTextRenderer;
use table::Part;

/// The display text of a Markdown (or plain) selection: what is planned into
/// chunks, highlighted and read.
pub fn to_display_text(text: &str) -> String {
    to_display(text).text
}

/// A display text, and what it does not show: which of its lines are rows of a table.
#[derive(Default)]
pub struct Display {
    pub text: String,
    tables: Vec<Table>,
}

/// A table whose columns have names.
struct Table {
    names: String,
    /// Where each row after the names starts, in bytes of the text.
    rows: Vec<usize>,
}

impl Display {
    /// The names of the columns, when a row of a table starts at `at`. `None` for the row of the
    /// names, which says them already.
    #[must_use]
    pub fn columns_at(&self, at: usize) -> Option<&str> {
        self.tables
            .iter()
            .find(|table| table.rows.contains(&at))
            .map(|table| table.names.as_str())
    }

    fn push(&mut self, part: Self) {
        if part.text.is_empty() {
            return;
        }
        if !self.text.is_empty() {
            self.text.push_str("\n\n");
        }
        let from = self.text.len();
        self.text.push_str(&part.text);
        self.tables
            .extend(part.tables.into_iter().map(|table| Table {
                rows: table.rows.iter().map(|row| row + from).collect(),
                ..table
            }));
    }
}

/// [`to_display_text`], with its tables.
pub fn to_display(text: &str) -> Display {
    let mut display = Display::default();
    for part in table::parts(text) {
        display.push(match part {
            Part::Text(text) => rendered(text),
            Part::Table(rows) => {
                let mut text = table::to_text(&rows, cell);
                if !text.ends_with(['.', '!', '?', '…']) {
                    text.push('.');
                }
                let tables = table::names(&rows).map(|names| Table {
                    names: table::to_text(std::slice::from_ref(names), cell),
                    rows: text.match_indices('\n').map(|(at, _)| at + 1).collect(),
                });
                Display {
                    text,
                    tables: tables.into_iter().collect(),
                }
            }
        });
    }
    display
}

/// Without the period a sentence gets. A cell is part of a line: read alone, "- 12" would be an item of
/// a list and "> 40" a quote, so it goes after a word.
fn cell(text: &str) -> String {
    const BEFORE: &str = "x";
    let said = rendered(&format!("{BEFORE} {text}"))
        .text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let said = said.strip_prefix(BEFORE).unwrap_or(&said).trim_start();
    match said.strip_suffix('.') {
        Some(said_only) if !text.ends_with('.') => said_only.to_owned(),
        _ => said.to_owned(),
    }
}

fn rendered(text: &str) -> Display {
    if text.trim().is_empty() {
        return Display::default();
    }

    let mut options = Options::empty();
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_TASKLISTS);
    options.insert(Options::ENABLE_FOOTNOTES);
    options.insert(Options::ENABLE_SMART_PUNCTUATION);

    let parser = Parser::new_ext(text, options);
    let mut renderer = SpeechTextRenderer::new(text);

    for event in parser {
        renderer.handle_event(event);
    }

    renderer.finish()
}
