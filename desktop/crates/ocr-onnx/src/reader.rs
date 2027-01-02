use std::path::Path;

use audie_platform::picture::Line;
use audie_user_text::UserText;
use ort::environment::Environment;

use crate::bullet;
use crate::digits;
use crate::lines::{self, Strip};
use crate::networks::{Network, OcrError, Table};
use crate::order;
use crate::picture::{Picture, Slice, number};
use crate::underline;

/// The two networks, ready to read.
pub struct Reader {
    finder: Network,
    reader: Network,
}

/// What each column of the second network means: nothing, one of these, or a space.
const LETTERS: &str = include_str!("letters.txt");
/// The names the two files have in the folder of the model.
const FINDER: &str = "detection.onnx";
const READER: &str = "recognition.onnx";

/// The first network takes sizes that are a multiple of this.
const GRID: usize = 32;
/// The second takes lines of this height.
const HEIGHT: usize = 48;
/// The narrowest line it was shown. A shorter one gets grey after it.
const NARROWEST: usize = 320;
/// A longer line is read in pieces. The network gets worse and slower with the width.
const WIDEST: usize = 1600;
/// How wide the space between two words is at least.
const SPACE: usize = 7;
/// Around the picture. A line that touches the edge is not found.
const MARGIN: f32 = 16.0;
/// Small pictures are enlarged up to this on the longer side, where 13 pixel letters are found.
const ENLARGED: f32 = 1600.0;
/// Larger ones are made smaller, or they take too much memory.
const LARGEST: f32 = 3200.0;
/// A line read with less than this is a drawing. One letter alone is easy to see in a drawing.
const IS_SURE: f32 = 0.5;
const IS_SURE_OF_ONE: f32 = 0.9;
/// The middles of two lines side by side are closer than this, in heights of a line.
const SAME_HEIGHT: f32 = 0.2;

impl Reader {
    /// `folder` has the files of the model.
    pub fn load(runtime: &Environment, folder: &Path, threads: usize) -> Result<Self, OcrError> {
        Ok(Self {
            finder: Network::load(runtime, &folder.join(FINDER), threads)?,
            reader: Network::load(runtime, &folder.join(READER), threads)?,
        })
    }

    /// The lines of text, in reading order.
    pub fn read(
        &mut self,
        picture: &Picture,
        is_cancelled: &dyn Fn() -> bool,
    ) -> Result<Vec<Line>, OcrError> {
        let strips = self.find(picture)?;
        let lean = page_lean(&strips);
        let clean = underline::without(picture, &strips);
        let picture = clean.as_ref().unwrap_or(picture);
        let mut lines = Vec::new();
        for strip in &strips {
            if is_cancelled() {
                return Err(OcrError::Cancelled);
            }
            if let Some(text) = self.read_line(picture, strip)? {
                lines.push(placed(strip, lean, text));
            }
        }
        Ok(order::in_order(lines))
    }

    fn find(&mut self, picture: &Picture) -> Result<Vec<Strip>, OcrError> {
        let (width, height) = (
            number(picture.width()) + 2.0 * MARGIN,
            number(picture.height()) + 2.0 * MARGIN,
        );
        let longest = width.max(height);
        let scale = (ENLARGED / longest).clamp(1.0, 2.0) * (LARGEST / longest).min(1.0);
        let on_grid = |size: f32| whole(size * scale).div_ceil(GRID).max(1) * GRID;
        let (columns, rows) = (on_grid(width), on_grid(height));
        let step = 1.0 / scale;
        let slice = Slice {
            corner: (-MARGIN, -MARGIN),
            along: (step, 0.0),
            down: (0.0, step),
        };
        let planes = picture.planes(slice, columns, rows, |color, plane| {
            // In the order the network was made with, whose planes were blue first.
            let (mean, spread) = match plane {
                0 => (0.485, 0.229),
                1 => (0.456, 0.224),
                _ => (0.406, 0.225),
            };
            (color - mean) / spread
        });
        let map = self.finder.run(&planes, columns, rows)?;
        let strips = lines::find(&map.values, map.columns).into_iter();
        Ok(strips
            .map(|strip| {
                let mut strip = strip.scaled(step);
                strip.middle = (strip.middle.0 - MARGIN, strip.middle.1 - MARGIN);
                strip
            })
            .collect())
    }

    /// `None` when it is not text after all.
    fn read_line(
        &mut self,
        picture: &Picture,
        strip: &Strip,
    ) -> Result<Option<UserText>, OcrError> {
        let (slice, length) = strip.slice(HEIGHT);
        let width = whole(length).max(1);
        let line = picture.planes(slice, width, HEIGHT, |color, _| color * 2.0 - 1.0);
        let mut text = Vec::new();
        for (start, end) in pieces(&line, width) {
            let padded = (end - start).max(NARROWEST);
            let mut planes = vec![0.0; padded * HEIGHT * 3];
            for (to, from) in planes.chunks_mut(padded).zip(line.chunks(width)) {
                for (to, from) in to.iter_mut().zip(from.iter().skip(start).take(end - start)) {
                    *to = *from;
                }
            }
            text.extend(written(&self.reader.run(&planes, padded, HEIGHT)?));
        }
        let text = text.join(" ");
        // The network reads this mark in some lines of a list and not in others.
        let is_missed = text.starts_with(char::is_alphanumeric) && bullet::is_first(&line, width);
        let mark = if is_missed { "• " } else { "" };
        Ok((!text.is_empty()).then(|| UserText::new(format!("{mark}{text}"))))
    }
}

/// Where each piece of a line starts and ends. It is cut where a column of points has the least
/// contrast, which is between two words.
fn pieces(line: &[f32], width: usize) -> Vec<(usize, usize)> {
    let mut contrast = vec![(f32::MAX, f32::MIN); width];
    for row in line.chunks(width) {
        for (range, value) in contrast.iter_mut().zip(row) {
            *range = (range.0.min(*value), range.1.max(*value));
        }
    }
    let count = width.div_ceil(WIDEST).max(1);
    let size = width / count;
    let mut cuts = vec![0];
    for piece in 1..count {
        // Near the end of an even piece, so none of them is a crumb.
        let around = (piece * size).saturating_sub(size / 4);
        let spaces = contrast.windows(SPACE).enumerate();
        let space = spaces
            .skip(around)
            .take(size / 2)
            .map(|(start, space)| {
                (
                    start,
                    space.iter().map(|(low, high)| high - low).sum::<f32>(),
                )
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        cuts.extend(space.map(|(start, _)| start + SPACE / 2));
    }
    cuts.push(width);
    cuts.windows(2)
        .filter_map(|cut| Some((*cut.first()?, *cut.last()?)))
        .collect()
}

/// The likeliest letter at each step, once for as long as it stays the same.
fn written(table: &Table) -> Option<String> {
    let mut text = String::new();
    let (mut sum, mut count) = (0.0, 0);
    let mut before = 0;
    for step in table.values.chunks(table.columns) {
        let likeliest = step.iter().copied().enumerate();
        let (letter, value) =
            likeliest.fold(
                (0, f32::MIN),
                |best, next| {
                    if next.1 > best.1 { next } else { best }
                },
            );
        if letter != 0 && letter != before {
            text.push_str(LETTERS.lines().nth(letter - 1).unwrap_or(" "));
            sum += value;
            count += 1;
        }
        before = letter;
    }
    let least = if text.trim().chars().count() == 1 {
        IS_SURE_OF_ONE
    } else {
        IS_SURE
    };
    let is_sure = count > 0 && sum / number(count) >= least;
    (is_sure && !text.trim().is_empty()).then(|| digits::corrected(text.trim()))
}

/// How much the page leans. The letters of a short line make it seem to lean when the page does not,
/// so where the lines are has the last word: what is side by side is at the same height.
fn page_lean(strips: &[Strip]) -> f32 {
    let lean = middle_lean(strips);
    if side_by_side(strips, 0.0) > side_by_side(strips, lean) {
        0.0
    } else {
        lean
    }
}

/// How many pairs are at the same height on a page that leans that much.
fn side_by_side(strips: &[Strip], lean: f32) -> usize {
    let (sin, cos) = lean.sin_cos();
    let mut heights: Vec<(f32, f32)> = strips
        .iter()
        .map(|strip| (strip.middle.1 * cos - strip.middle.0 * sin, strip.thickness))
        .collect();
    heights.sort_by(|a, b| a.0.total_cmp(&b.0));
    let beside = |index: usize, (height, thickness): (f32, f32)| {
        let below = heights.iter().skip(index + 1);
        below
            .take_while(|other| other.0 - height < thickness * SAME_HEIGHT)
            .count()
    };
    let pairs = heights.iter().enumerate();
    pairs.map(|(index, &strip)| beside(index, strip)).sum()
}

fn middle_lean(strips: &[Strip]) -> f32 {
    // A short one has no lean to speak of.
    let mut leans: Vec<f32> = strips
        .iter()
        .filter(|strip| strip.length > strip.thickness * 4.0)
        .map(|strip| strip.lean)
        .collect();
    leans.sort_by(f32::total_cmp);
    leans.get(leans.len() / 2).copied().unwrap_or_default()
}

/// Where the line would be if the page did not lean.
fn placed(strip: &Strip, lean: f32, text: UserText) -> Line {
    let (sin, cos) = lean.sin_cos();
    let (x, y) = strip.middle;
    let (along, down) = (x * cos + y * sin, y * cos - x * sin);
    Line {
        text,
        left: f64::from(along - strip.length / 2.0),
        top: f64::from(down - strip.thickness / 2.0),
        width: f64::from(strip.length),
        height: f64::from(strip.thickness),
        words: Vec::new(),
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a size, which is never negative"
)]
fn whole(size: f32) -> usize {
    size.round() as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A step for each letter, each one sure.
    fn table(steps: &[usize], sure: f32) -> Table {
        let columns = LETTERS.lines().count() + 2;
        let mut values = vec![0.0; columns * steps.len()];
        for (step, letter) in steps.iter().enumerate() {
            values[step * columns + letter] = sure;
        }
        Table { values, columns }
    }

    fn column(letter: &str) -> usize {
        LETTERS.lines().position(|l| l == letter).unwrap() + 1
    }

    #[test]
    fn a_letter_counts_once_until_something_comes_between() {
        let (o, v) = (column("o"), column("v"));
        let space = LETTERS.lines().count() + 1;
        let steps = [v, v, o, 0, o, space, space, column("ã"), 0];
        assert_eq!(written(&table(&steps, 0.9)).unwrap(), "voo ã");
        assert_eq!(written(&table(&steps, 0.4)), None);
        assert_eq!(written(&table(&[0, space, 0], 0.9)), None);
        assert_eq!(written(&table(&[o], 0.8)), None);
        assert_eq!(written(&table(&[o], 0.95)).unwrap(), "o");
    }

    #[test]
    fn a_long_line_is_cut_between_two_words() {
        // Letters are stripes, and the space is a little off the middle.
        let width = WIDEST + 200;
        let stripes = |x: usize| x.is_multiple_of(2) && !(950..960).contains(&x);
        let row = |on: bool| (0..width).map(move |x| if on && stripes(x) { 1.0 } else { -1.0 });
        let line: Vec<f32> = row(true).chain(row(false)).collect();
        let cut = pieces(&line, width);
        assert_eq!(cut.len(), 2);
        assert!((950..960).contains(&cut[0].1), "{cut:?}");
        assert_eq!((cut[0].0, cut[1].0, cut[1].1), (0, cut[0].1, width));
        assert_eq!(pieces(&[0.0; 40], 20), [(0, 20)]);
    }

    fn strip(x: f32, y: f32, length: f32, thickness: f32, lean: f32) -> Strip {
        Strip {
            middle: (x, y),
            length,
            thickness,
            lean,
        }
    }

    /// As they were found in a wide table. The only long one seems to lean, and the page does not.
    #[test]
    fn a_straight_table_does_not_lean_because_of_its_letters() {
        let table = [
            strip(130.0, 86.2, 116.0, 42.9, 0.0164),
            strip(547.1, 82.6, 85.1, 48.8, 0.073),
            strip(859.5, 87.5, 172.5, 48.5, 0.0),
            strip(1269.0, 85.5, 128.0, 39.0, 0.0),
            strip(159.4, 155.2, 173.4, 42.3, 0.0206),
            strip(537.1, 156.0, 67.1, 45.9, -0.0256),
            strip(828.0, 157.0, 106.1, 44.1, 0.0),
            strip(1226.0, 157.5, 46.6, 49.6, 0.0),
        ];
        assert!(middle_lean(&table) > 0.02);
        assert!(page_lean(&table).abs() < f32::EPSILON);
    }

    #[test]
    fn a_table_that_leans_is_put_straight() {
        let lean = 0.03_f32;
        let table: Vec<Strip> = [100.0, 170.0, 240.0]
            .iter()
            .flat_map(|y| [150.0, 600.0, 1200.0].map(|x| strip(x, y + x * lean, 190.0, 44.0, lean)))
            .collect();
        assert!((page_lean(&table) - lean).abs() < f32::EPSILON);
        // Nothing side by side: the lines say it alone.
        assert!((page_lean(&table[..1]) - lean).abs() < f32::EPSILON);
    }

    #[test]
    fn portuguese_has_all_its_letters() {
        for letter in "áàâãéêíóôõúçÁÀÂÃÉÊÍÓÔÕÚÇ".chars() {
            assert!(LETTERS.lines().any(|l| l == letter.to_string()), "{letter}");
        }
    }
}
