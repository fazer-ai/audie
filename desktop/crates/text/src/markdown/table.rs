//! Tables as apps copy them: a line for each row, and a tab between the cells.

use std::ops::Range;

use pulldown_cmark::{CodeBlockKind, Event, Parser, Tag};

/// The marks after which there is a pause already.
const ENDS: [char; 6] = ['.', '!', '?', ':', ';', '…'];

pub(super) enum Part<'a> {
    Text(&'a str),
    Table(Vec<Vec<String>>),
}

/// `text` in order, with its tables apart.
pub(super) fn parts(text: &str) -> Vec<Part<'_>> {
    let whole = whole_blocks(text);
    let mut parts = Vec::new();
    // Where the text not in `parts` starts, and where the lines with tabs do.
    let (mut from, mut tabbed) = (0, None);
    let mut at = 0;
    for line in text.split_inclusive('\n').chain([""]) {
        let is_whole = whole.iter().any(|block| block.contains(&at));
        if line.contains('\t') && !is_whole {
            tabbed.get_or_insert(at);
        } else if let Some(start) = tabbed.take()
            && let Some(rows) = rows(&text[start..at])
        {
            parts.push(Part::Text(&text[from..start]));
            parts.push(Part::Table(rows));
            from = at;
        }
        at += line.len();
    }
    parts.push(Part::Text(&text[from..]));
    parts
}

/// What means something else when cut: the code between fences, of which a fence left alone would take
/// all that comes after it, and HTML.
fn whole_blocks(text: &str) -> Vec<Range<usize>> {
    if !text.contains('\t') {
        return Vec::new();
    }
    Parser::new(text)
        .into_offset_iter()
        .filter_map(|(event, block)| match event {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(_)) | Tag::HtmlBlock) => Some(block),
            _ => None,
        })
        .collect()
}

/// The cells of `block`. `None` when the tabs are only the space before each line.
fn rows(block: &str) -> Option<Vec<Vec<String>>> {
    if block.lines().all(|line| line.starts_with('\t')) {
        return None;
    }
    let tabs = |line: &str| line.matches('\t').count();
    let most = block.lines().map(tabs).max()?;
    let mut rows: Vec<String> = Vec::new();
    for line in block.lines() {
        match rows.last_mut() {
            // A cell with two lines breaks its row in two.
            Some(row) if tabs(row) < most && tabs(row) + tabs(line) <= most => {
                row.push(' ');
                row.push_str(line);
            }
            _ => rows.push(line.to_owned()),
        }
    }
    let rows: Vec<Vec<String>> = rows
        .iter()
        .map(|row| row.split('\t').map(|cell| cell.trim().to_owned()).collect())
        .collect();
    let written = rows
        .iter()
        .flatten()
        .filter(|cell| !cell.is_empty())
        .count();
    let columns = (0..=most)
        .filter(|&column| {
            rows.iter()
                .any(|row| row.get(column).is_some_and(|cell| !cell.is_empty()))
        })
        .count();
    (rows.len() >= 2 && columns >= 2 && written * 2 >= rows.len() * (most + 1)).then_some(rows)
}

/// A pause after each cell and a longer one after each row, which stays on a line of its own. `say`
/// is what a cell is read as.
pub(super) fn to_text(rows: &[Vec<String>], say: impl Fn(&str) -> String) -> String {
    let mut text = String::new();
    for row in rows {
        let last = row.iter().rposition(|cell| !cell.is_empty());
        let Some(last) = last else { continue };
        if !text.is_empty() {
            if !text.ends_with(ENDS) {
                text.push(';');
            }
            text.push('\n');
        }
        for (column, cell) in row[..=last].iter().enumerate() {
            if column > 0 {
                text.push_str(if text.ends_with(ENDS) { " " } else { ", " });
            }
            let said = say(cell);
            // Without it, what comes after would seem to be in this column.
            text.push_str(if said.is_empty() { "-" } else { &said });
        }
    }
    text
}

/// The first row, when it has the names of the columns: all words, over at least one column of
/// values. A table of words alone may have names or not, and nothing tells which.
pub(super) fn names(rows: &[Vec<String>]) -> Option<&Vec<String>> {
    let is_written = |cell: &&String| !cell.is_empty();
    let mut rows = rows
        .iter()
        .filter(|row| row.iter().any(|cell| !cell.is_empty()));
    let first = rows.next()?;
    let rest: Vec<_> = rows.collect();
    let is_over_values = |column: usize| {
        let cells = || {
            rest.iter()
                .filter_map(|row| row.get(column))
                .filter(is_written)
        };
        let values = cells().filter(|cell| is_value(cell)).count();
        values > 0 && values * 2 > cells().count()
    };
    let has_values_below =
        (first.iter().enumerate()).any(|(column, cell)| !cell.is_empty() && is_over_values(column));
    (first.iter().filter(is_written).count() >= 2
        && !first.iter().any(|cell| is_value(cell))
        && has_values_below)
        .then_some(first)
}

/// An amount, a date, a time or a code: "12,5 kg", "US$ 40", "3/8", "10h30", "A-12". Not "1º trimestre".
fn is_value(cell: &str) -> bool {
    let Some(first) = cell.find(|c: char| c.is_ascii_digit()) else {
        return false;
    };
    let (before, number) = cell.split_at(first);
    let is_amount =
        before.trim_end().ends_with(['$', '€', '£', '¥']) || !before.contains(char::is_alphabetic);
    let number = number.split_whitespace().next().unwrap_or_default();
    let digits = cell.chars().filter(char::is_ascii_digit).count();
    let letters = cell.chars().filter(|c| c.is_alphabetic()).count();
    (is_amount && !number.contains(char::is_alphabetic)) || digits > letters
}
