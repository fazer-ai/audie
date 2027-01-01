//! The short cells of a table, which Windows leaves out.
//!
//! A number such as "2,0" that is far from everything else is not text to the recognition of Windows,
//! and the same number beside other words is. So when something in a row was not read, the rows are
//! drawn again with their cells close together, and only what was missed is taken from that reading.

use std::ops::Range;

use audie_platform::picture::Line;
use audie_user_text::UserText;

use crate::picture::Picture;

/// The middles of two lines of a row are closer than this, in heights of a line.
const SAME_ROW: f64 = 0.5;
/// The rest are in the height of the usual line too. The words of a cell are closer than this.
const WORD_GAP: f64 = 0.9;
/// Between the cells of a row drawn again.
const CELL_GAP: f64 = 1.0;
/// Between two rows drawn again.
const ROW_GAP: f64 = 0.8;
/// A letter goes this much out of the row at most, such as the comma of a cell nobody read.
const OVERHANG: f64 = 0.35;
/// What is narrower than this is dust.
const NARROWEST: f64 = 0.1;
/// What is wider than this is read wherever it is.
const WIDEST: f64 = 4.0;
/// Two colors that differ less than this, adding the three lights, are the same.
const SAME_COLOR: u32 = 90;

/// The rows with the cells close together.
pub(crate) struct Packed {
    pub picture: Picture,
    missed: Vec<Moved>,
}

/// A cell that was not read: where it is now, and how far it was.
struct Moved {
    across: Range<usize>,
    down: Range<usize>,
    left: f64,
    top: f64,
}

/// A word, and where it is in the picture of [`Packed`].
pub(crate) struct Word {
    pub text: String,
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

struct Row {
    down: Range<usize>,
    cells: Vec<Cell>,
}

struct Cell {
    across: Range<usize>,
    is_read: bool,
    is_missed: bool,
}

/// `None` when `lines` has all there is in the rows of `picture`.
pub(crate) fn packed(picture: &Picture, lines: &[Line]) -> Option<Packed> {
    let size = usual_height(lines)?;
    let mut rows: Vec<Row> = in_rows(lines)
        .iter()
        .filter_map(|row| row_of(picture, lines, row, size))
        .collect();
    let read: Vec<Range<usize>> = rows
        .iter()
        .flat_map(|row| &row.cells)
        .filter(|cell| cell.is_read)
        .map(|cell| cell.across.clone())
        .collect();
    let mut has_missed = false;
    for cell in rows.iter_mut().flat_map(|row| &mut row.cells) {
        let across = &cell.across;
        // A column with nothing read in any row is of drawings, such as the icons of a menu.
        let is_of_text =
            (read.iter()).any(|read| read.start < across.end && across.start < read.end);
        cell.is_missed = !cell.is_read
            && is_of_text
            && (size * NARROWEST..size * WIDEST).contains(&(across.len() as f64));
        has_missed |= cell.is_missed;
    }
    has_missed.then(|| draw(picture, &rows, size))
}

impl Packed {
    /// `lines` with the cells that were missed, each beside what is at its left.
    pub(crate) fn fill(&self, lines: &mut Vec<Line>, words: &[Word]) {
        for cell in &self.missed {
            let inside: Vec<&Word> = words.iter().filter(|word| cell.has(word)).collect();
            let text: Vec<&str> = inside.iter().map(|word| word.text.as_str()).collect();
            let text = text.join(" ");
            if !text.contains(char::is_alphanumeric) {
                continue;
            }
            let least = |side: fn(&Word) -> f64| {
                inside
                    .iter()
                    .map(|word| side(word))
                    .fold(f64::MAX, f64::min)
            };
            let most =
                |side: fn(&Word) -> f64| inside.iter().map(|word| side(word)).fold(0.0, f64::max);
            let (left, top) = (least(|word| word.left), least(|word| word.top));
            let line = Line {
                text: UserText::new(text),
                left: left + cell.left,
                top: top + cell.top,
                width: most(|word| word.left + word.width) - left,
                height: most(|word| word.top + word.height) - top,
            };
            lines.insert(place_of(lines, &line), line);
        }
    }
}

impl Moved {
    fn has(&self, word: &Word) -> bool {
        let (x, y) = (word.left + word.width / 2.0, word.top + word.height / 2.0);
        let is_in =
            |range: &Range<usize>, at: f64| (range.start as f64..range.end as f64).contains(&at);
        is_in(&self.across, x) && is_in(&self.down, y)
    }
}

fn middle(line: &Line) -> f64 {
    line.top + line.height / 2.0
}

fn is_same_row(a: &Line, b: &Line) -> bool {
    (middle(a) - middle(b)).abs() < a.height.min(b.height) * SAME_ROW
}

fn usual_height(lines: &[Line]) -> Option<f64> {
    let mut heights: Vec<f64> = lines.iter().map(|line| line.height).collect();
    heights.sort_by(f64::total_cmp);
    heights.get(heights.len() / 2).copied()
}

/// Where `new` goes in the order of reading.
fn place_of(lines: &[Line], new: &Line) -> usize {
    let row = || {
        let lines = lines.iter().enumerate();
        lines.filter(|(_, line)| is_same_row(line, new))
    };
    let before = row()
        .filter(|(_, line)| line.left < new.left)
        .max_by(|a, b| a.1.left.total_cmp(&b.1.left));
    let after = || row().min_by(|a, b| a.1.left.total_cmp(&b.1.left));
    match before {
        Some((index, _)) => index + 1,
        None => after().map_or(lines.len(), |(index, _)| index),
    }
}

fn in_rows(lines: &[Line]) -> Vec<Vec<&Line>> {
    let mut sorted: Vec<&Line> = lines.iter().collect();
    sorted.sort_by(|a, b| middle(a).total_cmp(&middle(b)));
    let mut rows: Vec<Vec<&Line>> = Vec::new();
    for line in sorted {
        match rows.last_mut() {
            Some(row) if row.iter().all(|other| is_same_row(other, line)) => row.push(line),
            _ => rows.push(vec![line]),
        }
    }
    rows
}

/// The cells of a row, read or not. `None` when there is only one.
fn row_of(picture: &Picture, lines: &[Line], row: &[&Line], size: f64) -> Option<Row> {
    let top = row.iter().map(|line| line.top).fold(f64::MAX, f64::min);
    let bottom = row
        .iter()
        .map(|line| line.top + line.height)
        .fold(0.0, f64::max);
    let down = with_overhang(
        picture,
        points(top)..points(bottom).min(picture.height),
        size,
    )?;
    // The lines of the next column of a page may be a little higher, and so of another row.
    let is_read = |across: &Range<usize>| {
        lines.iter().any(|line| {
            line.left < across.end as f64
                && line.left + line.width > across.start as f64
                && line.top < bottom
                && line.top + line.height > top
        })
    };
    let cells: Vec<Cell> = pieces(picture, &down, size)
        .into_iter()
        .map(|across| Cell {
            is_read: is_read(&across),
            is_missed: false,
            across,
        })
        .collect();
    (cells.len() > 1).then_some(Row { down, cells })
}

/// The row up to where nothing is drawn, above and below.
fn with_overhang(picture: &Picture, row: Range<usize>, size: f64) -> Option<Range<usize>> {
    let changes = |y: usize| -> Vec<bool> {
        let points = row_at(picture, y);
        points
            .windows(2)
            .map(|pair| !is_same(pair[0], pair[1]))
            .collect()
    };
    // What changes at every height is the border of a table.
    let borders = row
        .clone()
        .map(changes)
        .reduce(|all, one| all.iter().zip(one).map(|(a, b)| *a && b).collect())?;
    let is_empty = |y: &usize| !changes(*y).iter().zip(&borders).any(|(a, b)| *a && !b);
    let most = points(size * OVERHANG);
    let (top, bottom) = (
        row.start.saturating_sub(most),
        (row.end + most).min(picture.height),
    );
    let start = (top..row.start).rev().find(is_empty).unwrap_or(top);
    let end = (row.end..bottom).find(is_empty).map_or(bottom, |y| y + 1);
    Some(start..end)
}

/// What is drawn in a row, from the left, each one apart from the next. A border of a table has one
/// color from top to bottom, as the paper does.
fn pieces(picture: &Picture, down: &Range<usize>, size: f64) -> Vec<Range<usize>> {
    let first = row_at(picture, down.start);
    let mut is_drawn = vec![false; picture.width];
    for y in down.clone() {
        for ((drawn, point), above) in is_drawn.iter_mut().zip(row_at(picture, y)).zip(first) {
            *drawn |= !is_same(*point, *above);
        }
    }
    let mut pieces: Vec<Range<usize>> = Vec::new();
    for (x, _) in is_drawn.iter().enumerate().filter(|(_, drawn)| **drawn) {
        match pieces.last_mut() {
            Some(piece) if ((x - piece.end) as f64) < size * WORD_GAP => piece.end = x + 1,
            _ => pieces.push(x..x + 1),
        }
    }
    pieces
}

fn draw(picture: &Picture, rows: &[Row], size: f64) -> Packed {
    let (gap, between) = (points(size * CELL_GAP), points(size * ROW_GAP));
    let across =
        |row: &Row| -> usize { row.cells.iter().map(|cell| cell.across.len() + gap).sum() };
    let width = gap + rows.iter().map(across).max().unwrap_or_default();
    let height = between
        + rows
            .iter()
            .map(|row| row.down.len() + between)
            .sum::<usize>();
    let paper = picture.pixels.first().copied().unwrap_or_default();
    let mut pixels = vec![paper; width * height];
    let mut missed = Vec::new();
    let mut top = between;
    for row in rows {
        let mut left = gap;
        // A row may have a color of its own.
        let color = (row.cells.first())
            .and_then(|cell| {
                let beside = cell.across.start.saturating_sub(1);
                row_at(picture, row.down.start).get(beside)
            })
            .copied()
            .unwrap_or(paper);
        for (y, line) in row
            .down
            .clone()
            .zip(pixels.chunks_exact_mut(width).skip(top))
        {
            line.fill(color);
            let mut left = gap;
            for cell in &row.cells {
                let to = left..left + cell.across.len();
                line[to].copy_from_slice(&row_at(picture, y)[cell.across.clone()]);
                left += cell.across.len() + gap;
            }
        }
        for cell in &row.cells {
            if cell.is_missed {
                missed.push(Moved {
                    across: left..left + cell.across.len(),
                    down: top..top + row.down.len(),
                    left: cell.across.start as f64 - left as f64,
                    top: row.down.start as f64 - top as f64,
                });
            }
            left += cell.across.len() + gap;
        }
        top += row.down.len() + between;
    }
    Packed {
        picture: Picture {
            width,
            height,
            pixels,
        },
        missed,
    }
}

fn row_at(picture: &Picture, y: usize) -> &[u32] {
    let start = y * picture.width;
    picture
        .pixels
        .get(start..start + picture.width)
        .unwrap_or_default()
}

fn is_same(a: u32, b: u32) -> bool {
    let lights = a.to_le_bytes().into_iter().zip(b.to_le_bytes()).take(3);
    lights.map(|(a, b)| u32::from(a.abs_diff(b))).sum::<u32>() < SAME_COLOR
}

/// A place in the picture, which is never before its start.
fn points(at: f64) -> usize {
    at.max(0.0).round() as usize
}
