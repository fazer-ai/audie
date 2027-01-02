//! The tables of a picture.
//!
//! What finds text in a picture often reads a table one column after the other. Where each piece is
//! says which row and which column it belongs to.

use std::ops::Range;

use crate::picture::{Line, Written, text_of_page};

/// How far the middles of two pieces of a row may be, in heights of a line.
const SAME_ROW: f64 = 0.5;
/// The words of a cell are closer than this, in heights of a line. Between columns there may be little
/// more.
const WORD_GAP: f64 = 0.7;
/// More space than this between two rows, in heights of a line, and the table is over.
const ROW_GAP: f64 = 3.0;
/// The lines of a cell are closer than this, in heights of a line.
const CELL_GAP: f64 = 0.5;
/// The box around a line has some space around the letters too, and it touches the next.
const SLACK: f64 = 0.15;
/// A column of a page has at least this many words in a line, and few cells do.
const PROSE_WORDS: usize = 4;

pub(crate) struct Table {
    /// The places of its lines, in order.
    pub lines: Vec<usize>,
    grid: Grid,
}

impl Table {
    /// The cells of a row are apart by a tab, as in what a browser copies.
    pub(crate) fn written(&self, lines: &[Line]) -> Written {
        let mut text = Written::default();
        for (at, row) in self.grid.iter().enumerate() {
            if at > 0 {
                text.text.push('\n');
            }
            for (at, cell) in row.iter().enumerate() {
                if at > 0 {
                    text.text.push('\t');
                }
                let cell: Vec<Line> = cell.iter().map(|&i| lines[i].clone()).collect();
                text.push(text_of_page(&cell, &[]).in_one_line());
            }
        }
        text
    }
}

/// The tables in `lines`, from the top.
pub(crate) fn tables(lines: &[Line]) -> Vec<Table> {
    let rows = rows(lines);
    let mut found = Vec::new();
    let mut at = 0;
    while at < rows.len() {
        match table_at(lines, &rows[at..]) {
            Some((table, taken)) => {
                found.push(table);
                at += taken;
            }
            None => at += 1,
        }
    }
    found
}

fn middle(line: &Line) -> f64 {
    line.top + line.height / 2.0
}

/// The pieces side by side, from the top, and each row from the left.
fn rows(lines: &[Line]) -> Vec<Vec<usize>> {
    let mut order: Vec<usize> = (0..lines.len())
        .filter(|&i| !lines[i].text.is_blank())
        .collect();
    order.sort_by(|&a, &b| middle(&lines[a]).total_cmp(&middle(&lines[b])));
    let mut rows: Vec<Vec<usize>> = Vec::new();
    for i in order {
        let line = &lines[i];
        match rows.last_mut() {
            Some(row)
                if row.iter().all(|&other| {
                    let other = &lines[other];
                    (middle(line) - middle(other)).abs() < line.height.min(other.height) * SAME_ROW
                }) =>
            {
                row.push(i);
            }
            _ => rows.push(vec![i]),
        }
    }
    for row in &mut rows {
        row.sort_by(|&a, &b| lines[a].left.total_cmp(&lines[b].left));
    }
    rows
}

/// Whether there are at least two cells in it, and not the words of one line.
fn has_cells(lines: &[Line], row: &[usize]) -> bool {
    row.windows(2)
        .any(|pair| !is_same_cell(&lines[pair[0]], &lines[pair[1]]))
}

fn is_same_cell(before: &Line, line: &Line) -> bool {
    line.left - before.left - before.width < before.height.min(line.height) * WORD_GAP
}

/// The table that starts at the first of `rows`, and how many of them it takes.
fn table_at(lines: &[Line], rows: &[Vec<usize>]) -> Option<(Table, usize)> {
    if !has_cells(lines, rows.first()?) {
        return None;
    }
    let mut columns = Vec::new();
    let mut taken = 0;
    let mut wide = 0;
    let mut bottom = f64::MAX;
    for (at, row) in rows.iter().enumerate() {
        let height = row.iter().map(|&i| lines[i].height).fold(0.0, f64::max);
        let top = row.iter().map(|&i| lines[i].top).fold(f64::MAX, f64::min);
        if top - bottom > height * ROW_GAP {
            break;
        }
        let with_row = joined(&columns, lines, row);
        let is_wide = has_cells(lines, row);
        // Another cell never makes two columns one. Only a row with cells makes a column, or a cell in
        // the middle of the two lines of another, which is at the height of neither.
        let is_new = with_row.len() > columns.len();
        let makes_column = || is_wide || is_between_lines(lines, rows, at);
        if with_row.len() < columns.len() || (is_new && !makes_column()) {
            break;
        }
        columns = with_row;
        wide += usize::from(is_wide);
        taken += 1;
        bottom = row
            .iter()
            .map(|&i| lines[i].top + lines[i].height)
            .fold(0.0, f64::max);
    }
    let rows = &rows[..taken];
    if wide < 2 || columns.len() < 2 || are_columns_of_a_page(lines, rows, &columns) {
        return None;
    }
    let grid =
        grid_by_space(lines, rows, &columns).or_else(|| grid_by_line(lines, rows, &columns))?;
    let cells = grid
        .iter()
        .flatten()
        .filter(|cell| !cell.is_empty())
        .count();
    if grid.len() < 2 || cells * 2 < grid.len() * columns.len() {
        return None;
    }
    let mut of_table: Vec<usize> = rows.iter().flatten().copied().collect();
    of_table.sort_unstable();
    Some((
        Table {
            lines: of_table,
            grid,
        },
        taken,
    ))
}

/// Whether the row `at` is one piece, in the middle of two lines of a cell: one in the row above and
/// one in the row below. Those touch, or nearly. In a slanted table one or the other is not so.
fn is_between_lines(lines: &[Line], rows: &[Vec<usize>], at: usize) -> bool {
    let around = at.checked_sub(1).and_then(|from| rows.get(from..from + 3));
    let Some([above, row, below]) = around else {
        return false;
    };
    let &[piece] = row.as_slice() else {
        return false;
    };
    let piece = &lines[piece];
    above.iter().map(|&i| &lines[i]).any(|first| {
        below.iter().map(|&i| &lines[i]).any(|second| {
            let end = first.top + first.height;
            let center = f64::midpoint(first.top, second.top + second.height);
            first.left < second.left + second.width
                && second.left < first.left + first.width
                && second.top - end < second.height * 2.0 * SLACK
                && (center - middle(piece)).abs() < piece.height * SLACK
        })
    })
}

type Columns = Vec<Range<f64>>;

/// `columns` with the pieces of one more row, from the left.
fn joined(columns: &Columns, lines: &[Line], row: &[usize]) -> Columns {
    let mut pieces: Columns = Vec::new();
    let mut before: Option<&Line> = None;
    for &i in row {
        let line = &lines[i];
        let end = line.left + line.width;
        match pieces.last_mut() {
            Some(last) if before.is_some_and(|before| is_same_cell(before, line)) => {
                last.end = last.end.max(end);
            }
            _ => pieces.push(line.left..end),
        }
        before = Some(line);
    }
    let mut all: Columns = columns.iter().cloned().chain(pieces).collect();
    all.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut merged: Columns = Vec::new();
    for piece in all {
        match merged.last_mut() {
            Some(last) if piece.start < last.end => last.end = last.end.max(piece.end),
            _ => merged.push(piece),
        }
    }
    merged
}

fn column_of(columns: &Columns, line: &Line) -> usize {
    let middle = line.left + line.width / 2.0;
    columns
        .iter()
        .position(|column| middle < column.end)
        .unwrap_or(columns.len() - 1)
}

/// A page in columns has its lines side by side too, but they are long, or go on in the next one.
/// A table may have one column like that.
fn are_columns_of_a_page(lines: &[Line], rows: &[Vec<usize>], columns: &Columns) -> bool {
    let is_prose = |column: usize| {
        let texts: Vec<&str> = rows
            .iter()
            .flatten()
            .filter(|&&i| column_of(columns, &lines[i]) == column)
            .map(|&i| lines[i].text.expose().trim())
            .collect();
        let words: usize = texts
            .iter()
            .map(|text| text.split_whitespace().count())
            .sum();
        let cut = texts
            .windows(2)
            .filter(|pair| goes_on(pair[0], pair[1]))
            .count();
        words >= texts.len() * PROSE_WORDS
            || (words * 2 >= texts.len() * PROSE_WORDS && cut * 3 > texts.len())
    };
    (0..columns.len())
        .filter(|&column| is_prose(column))
        .count()
        >= 2
}

/// Whether `next` is in the middle of a sentence of `text`.
fn goes_on(text: &str, next: &str) -> bool {
    !text.ends_with(['.', '!', '?', ':', ';', '…']) && next.starts_with(char::is_lowercase)
}

/// Rows of columns of the pieces in each cell.
type Grid = Vec<Vec<Vec<usize>>>;

/// By the space between the rows, which tells it from the space between the lines of a cell. It
/// works wherever in the cell the text is. `None` when the rows are as close as the lines.
fn grid_by_space(lines: &[Line], rows: &[Vec<usize>], columns: &Columns) -> Option<Grid> {
    struct Cell {
        column: usize,
        lines: Vec<usize>,
        top: f64,
        bottom: f64,
    }
    let mut cells: Vec<Cell> = Vec::new();
    for &i in rows.iter().flatten() {
        let line = &lines[i];
        let column = column_of(columns, line);
        let slack = line.height * SLACK;
        let (top, bottom) = (line.top + slack, line.top + line.height - slack);
        match cells.iter_mut().rev().find(|cell| cell.column == column) {
            Some(cell) if top - cell.bottom < line.height * (CELL_GAP + 2.0 * SLACK) => {
                cell.lines.push(i);
                cell.bottom = cell.bottom.max(bottom);
            }
            _ => cells.push(Cell {
                column,
                lines: vec![i],
                top,
                bottom,
            }),
        }
    }
    cells.sort_by(|a, b| a.top.total_cmp(&b.top));
    let mut grid: Grid = Vec::new();
    let mut end = f64::MIN;
    for cell in cells {
        if cell.top >= end {
            grid.push(vec![Vec::new(); columns.len()]);
        }
        end = end.max(cell.bottom);
        let place = &mut grid.last_mut()?[cell.column];
        // Two cells of a column in the same row: the rows are not apart.
        if !place.is_empty() {
            return None;
        }
        *place = cell.lines;
    }
    (grid.len() >= 2).then_some(grid)
}

/// A line for each row, but one with nothing in the first column goes on from the row above. `None`
/// for a page beside a menu, whose sentences do not end where a new row would start.
fn grid_by_line(lines: &[Line], rows: &[Vec<usize>], columns: &Columns) -> Option<Grid> {
    let mut grid: Grid = Vec::new();
    for row in rows {
        let goes_on = row.len() == 1 && column_of(columns, &lines[row[0]]) > 0;
        if !goes_on || grid.is_empty() {
            grid.push(vec![Vec::new(); columns.len()]);
        }
        if let Some(cells) = grid.last_mut() {
            for &i in row {
                cells[column_of(columns, &lines[i])].push(i);
            }
        }
    }
    let text = |i: usize| lines[i].text.expose().trim();
    let is_cut = (0..columns.len()).any(|column| {
        let cut = grid
            .windows(2)
            .filter_map(|pair| Some((*pair[0][column].last()?, *pair[1][column].first()?)))
            .filter(|&(last, first)| {
                text(first).split_whitespace().count() >= PROSE_WORDS
                    && goes_on(text(last), text(first))
            })
            .count();
        cut * 3 > grid.len()
    });
    (!is_cut).then_some(grid)
}

#[cfg(test)]
mod tests;
