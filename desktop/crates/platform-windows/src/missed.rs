//! The short cells of a table, which Windows leaves out.
//!
//! A number such as "2,0" that is far from everything else is not text to the recognition of Windows,
//! and the same number beside other words is. So when something in a row was not read, the rows are
//! drawn again with their cells close together, and only what was missed is taken from that reading.

use std::ops::{Range, RangeInclusive};

use audie_platform::picture::Line;
use audie_user_text::UserText;

use crate::picture::Picture;
use crate::slant::with_places;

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
/// What is higher than this is a drawing.
const HIGHEST: f64 = 1.6;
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
    is_alone: bool,
    /// See [`Row`].
    middles: RangeInclusive<f64>,
}

/// A word, and where it is in the picture that was read.
#[derive(Clone)]
pub(crate) struct Word {
    pub text: String,
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

struct Row {
    down: Range<usize>,
    /// From the highest to the lowest middle of the lines that were read in it.
    middles: RangeInclusive<f64>,
    cells: Vec<Cell>,
}

struct Cell {
    across: Range<usize>,
    /// The one of its row, or all there is of a cell that was not read, which may go out of it.
    down: Range<usize>,
    is_read: bool,
    is_missed: bool,
    /// Nothing was read in its column.
    is_alone: bool,
}

impl Row {
    /// The cells as they are drawn again. A number at the end of a row is still read less than one
    /// between two words, so a cell that was read comes after it once more.
    fn in_order(&self) -> impl Iterator<Item = &Cell> {
        let is_last_missed = self.cells.last().is_some_and(|cell| cell.is_missed);
        let again = self.cells.iter().find(|cell| cell.is_read);
        self.cells.iter().chain(again.filter(|_| is_last_missed))
    }

    /// What is drawn again of a cell.
    fn drawn<'a>(&'a self, cell: &'a Cell) -> &'a Range<usize> {
        if cell.is_missed {
            &cell.down
        } else {
            &self.down
        }
    }

    fn height(&self) -> usize {
        let heights = self.cells.iter().map(|cell| self.drawn(cell).len());
        heights.max().unwrap_or_default()
    }
}

/// `lines` with the cells of a table that were left out, which `read` looks for in the picture it is
/// given. `None` when it was stopped. When it fails there is still the rest.
pub(crate) fn with_missed<E: std::fmt::Display>(
    picture: &Picture,
    mut lines: Vec<Line>,
    read: impl FnOnce(&Picture) -> Result<Option<Vec<Word>>, E>,
) -> Option<Vec<Line>> {
    let Some(packed) = packed(picture, &lines) else {
        return Some(lines);
    };
    match read(&packed.picture) {
        Ok(words) => packed.fill(&mut lines, &words?),
        Err(error) => tracing::warn!(%error, "what was missed in a table stays out"),
    }
    Some(lines)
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
    for row in &mut rows {
        let across: Vec<Range<usize>> = row.cells.iter().map(|cell| cell.across.clone()).collect();
        // What goes over two cells of the row, such as the title of a window, is not of its columns.
        let is_over_one = |read: &&Range<usize>| {
            let under = across.iter().filter(|across| overlap(read, across));
            under.count() == 1
        };
        let columns: Vec<&Range<usize>> = read.iter().filter(is_over_one).collect();
        for cell in &mut row.cells {
            cell.is_alone = !columns.iter().any(|read| overlap(read, &cell.across));
        }
    }
    for cell in rows.iter_mut().flat_map(|row| &mut row.cells) {
        cell.is_missed = !cell.is_read
            && (size * NARROWEST..size * WIDEST).contains(&(cell.across.len() as f64))
            && (cell.down.len() as f64) < size * HIGHEST;
    }
    keep_once(&mut rows);
    let has_missed = rows
        .iter()
        .flat_map(|row| &row.cells)
        .any(|cell| cell.is_missed);
    has_missed.then(|| draw(picture, &rows, size))
}

/// Beside a cell of two lines there are rows one over the other, and what is in the middle is in all
/// of them. It stays only in one, which has it whole if there is such a row.
fn keep_once(rows: &mut [Row]) {
    let mut kept: Vec<(Range<usize>, Range<usize>)> = Vec::new();
    for is_whole in [true, false] {
        for row in rows.iter_mut() {
            row.cells.retain(|cell| {
                if !cell.is_missed || is_inside(&cell.down, &row.down) != is_whole {
                    return true;
                }
                // Two cells one over the other may share the empty edge between them.
                let inside = cell.down.start + 1..cell.down.end - 1;
                let is_new = !kept
                    .iter()
                    .any(|(across, down)| overlap(across, &cell.across) && overlap(down, &inside));
                if is_new {
                    kept.push((cell.across.clone(), cell.down.clone()));
                }
                is_new
            });
        }
    }
}

fn overlap(a: &Range<usize>, b: &Range<usize>) -> bool {
    a.start < b.end && b.start < a.end
}

fn is_inside(a: &Range<usize>, b: &Range<usize>) -> bool {
    b.start <= a.start && a.end <= b.end
}

impl Packed {
    /// `lines` with the cells that were missed, each beside what is at its left.
    pub(crate) fn fill(&self, lines: &mut Vec<Line>, words: &[Word]) {
        let found: Vec<(Vec<&Word>, String)> = (self.missed.iter())
            .map(|cell| {
                let inside: Vec<&Word> = words.iter().filter(|word| cell.has(word)).collect();
                let text: Vec<&str> = inside.iter().map(|word| word.text.as_str()).collect();
                let text = text.join(" ");
                (inside, text)
            })
            .collect();
        for (cell, (inside, text)) in self.missed.iter().zip(&found) {
            // A drawing may look like one letter, such as what closes a window, or like one digit,
            // and then another of its column looks like a letter.
            let is_one = |text: &str| text.chars().filter(|c| c.is_alphanumeric()).count() == 1;
            let is_drawing = || {
                let mut column = self.missed.iter().zip(&found);
                is_one(text)
                    && column.any(|(other, (_, text))| {
                        overlap(&other.before(), &cell.before())
                            && is_one(text)
                            && text.contains(char::is_alphabetic)
                    })
            };
            if !text.contains(char::is_alphanumeric) || cell.is_alone && is_drawing() {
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
            let mut line = Line {
                text: UserText::new(text.as_str()),
                left: left + cell.left,
                top: top + cell.top,
                width: most(|word| word.left + word.width) - left,
                height: most(|word| word.top + word.height) - top,
                words: Vec::new(),
            };
            let moved = inside.iter().map(|word| Word {
                left: word.left + cell.left,
                ..(*word).clone()
            });
            line = with_places(line, &moved.collect::<Vec<_>>());
            if let Some((index, beside)) = place_of(lines, &line, &cell.middles) {
                // In the middle of a cell of two lines it is at the height of none of them. It would
                // be a row of its own, and a table ends there.
                (line.top, line.height) = (beside.top, beside.height);
                lines.insert(index, line);
            }
        }
    }
}

impl Moved {
    /// Where it was from side to side.
    fn before(&self) -> Range<usize> {
        let at = |x: usize| points(x as f64 + self.left);
        at(self.across.start)..at(self.across.end)
    }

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

/// Where `new` goes in the order of reading, and the line of its row that is closest to it, which in
/// a page with columns is the one of its own.
fn place_of<'a>(
    lines: &'a [Line],
    new: &Line,
    middles: &RangeInclusive<f64>,
) -> Option<(usize, &'a Line)> {
    let row = lines.iter().enumerate();
    let (index, beside) = row
        .filter(|(_, line)| middles.contains(&middle(line)))
        .min_by(|a, b| apart(a.1, new).total_cmp(&apart(b.1, new)))?;
    Some((index + usize::from(beside.left < new.left), beside))
}

/// The space between two lines, from side to side.
fn apart(a: &Line, b: &Line) -> f64 {
    (b.left - a.left - a.width).max(a.left - b.left - b.width)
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
        .filter_map(|across| {
            let mut cell = Cell {
                is_read: is_read(&across),
                is_missed: false,
                is_alone: false,
                across,
                down: down.clone(),
            };
            if !cell.is_read {
                let row = points(top)..points(bottom).min(picture.height);
                // What begins just out of the row is not in it, and is drawn all the same.
                (cell.across, cell.down) = whole(picture, &cell.across, row, size)
                    .or_else(|| whole(picture, &cell.across, down.clone(), size))?;
                // The line of a row a little over or under this one, which in a slanted picture is not
                // just where the cell is.
                cell.is_read = lines.iter().any(|line| {
                    let across = points(line.left)..points(line.left + line.width);
                    let end = cell.down.end.min(points(line.top + line.height));
                    let both = end.saturating_sub(cell.down.start.max(points(line.top)));
                    overlap(&across, &cell.across) && both * 4 > cell.down.len()
                });
            }
            Some(cell)
        })
        .collect();
    let middles = row.iter().map(|line| middle(line));
    let middles = middles.clone().fold(f64::MAX, f64::min)..=middles.fold(0.0, f64::max);
    (cells.len() > 1).then_some(Row {
        down,
        middles,
        cells,
    })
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

/// All there is of a cell that may go out of its `row`, with nothing drawn at the edges. `None` when
/// nothing of it is in the row.
fn whole(
    picture: &Picture,
    across: &Range<usize>,
    row: Range<usize>,
    size: f64,
) -> Option<(Range<usize>, Range<usize>)> {
    // With the paper at its sides, up to a border, as the top of a "7" is wider than the rest of it
    // and has one color from side to side.
    let is_paper = |x: &usize| {
        let mut rows = row.clone().map(|y| row_at(picture, y));
        rows.all(|points| is_same(points[*x], points[x + 1]))
    };
    let most = points(size * WORD_GAP / 2.0);
    let (left, right) = (across.start.saturating_sub(1), across.end);
    let start = (left.saturating_sub(most)..left).rev().take_while(is_paper);
    let end = (right..(right + most).min(picture.width - 1)).take_while(is_paper);
    let around = start.last().unwrap_or(left)..(end.last().unwrap_or(right) + 2).min(picture.width);
    let is_empty = |y: &usize| {
        let points = row_at(picture, *y).get(around.clone()).unwrap_or_default();
        points.windows(2).all(|pair| is_same(pair[0], pair[1]))
    };
    let is_drawn = |y: &usize| !is_empty(y);
    let first = row.clone().find(is_drawn)?;
    let last = row.clone().rev().find(is_drawn)?;
    let most = points(size * HIGHEST);
    let (top, bottom) = (
        first.saturating_sub(most),
        (last + most).min(picture.height),
    );
    let start = (top..first).rev().find(is_empty).unwrap_or(top);
    let end = (last..bottom).find(is_empty).map_or(bottom, |y| y + 1);
    // What was out of the row may be wider than what was in it.
    let pieces = pieces(picture, &(start..end), size);
    let piece = pieces.into_iter().find(|piece| overlap(piece, across));
    Some((piece.unwrap_or_else(|| across.clone()), start..end))
}

/// What is drawn in a row, from the left, each one apart from the next. A border of a table has one
/// color from top to bottom, as the paper does, and what is at its sides is never one cell.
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
            Some(piece)
                if ((x - piece.end) as f64) < size * WORD_GAP
                    && !has_border(first, piece.end..x) =>
            {
                piece.end = x + 1;
            }
            _ => pieces.push(x..x + 1),
        }
    }
    pieces
}

/// In what is not drawn between two things, which is at every height as it is in `first`.
fn has_border(first: &[u32], between: Range<usize>) -> bool {
    first[between]
        .windows(2)
        .any(|pair| !is_same(pair[0], pair[1]))
}

fn draw(picture: &Picture, rows: &[Row], size: f64) -> Packed {
    let (gap, between) = (points(size * CELL_GAP), points(size * ROW_GAP));
    let across = |row: &Row| -> usize { row.in_order().map(|cell| cell.across.len() + gap).sum() };
    let width = gap + rows.iter().map(across).max().unwrap_or_default();
    let height = between + rows.iter().map(|row| row.height() + between).sum::<usize>();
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
        pixels[top * width..(top + row.height()) * width].fill(color);
        for cell in row.in_order() {
            let down = row.drawn(cell);
            // What goes out of the row is drawn in the middle of it, beside the rest.
            let at = match is_inside(down, &row.down) {
                true => top + down.start - row.down.start,
                false => top + (row.height() - down.len()) / 2,
            };
            let to = left..left + cell.across.len();
            for (y, line) in down.clone().zip(pixels.chunks_exact_mut(width).skip(at)) {
                line[to.clone()].copy_from_slice(&row_at(picture, y)[cell.across.clone()]);
            }
            if cell.is_missed {
                missed.push(Moved {
                    across: to,
                    down: top..top + row.height(),
                    left: cell.across.start as f64 - left as f64,
                    top: down.start as f64 - at as f64,
                    is_alone: cell.is_alone,
                    middles: row.middles.clone(),
                });
            }
            left += cell.across.len() + gap;
        }
        top += row.height() + between;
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
