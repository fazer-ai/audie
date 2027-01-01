//! The dot before an entry of a list. Without it, an entry goes on from the one above.

use crate::picture::number;

/// All of these are parts of the height of the line.
const SMALLEST: f32 = 0.1;
const LARGEST: f32 = 0.45;
/// Before the letters there is at least this, which is more than between two words.
const SPACE: f32 = 0.25;
/// The dot is around the middle of the line, and not on the floor as a period is.
const MIDDLE: std::ops::Range<f32> = 0.4..0.65;
/// How much of its square a round dot takes, with its edges left out.
const FULL: f32 = 0.6;
/// How far from the color of the paper ink is, in parts of the whole contrast.
const IS_INK: f32 = 0.5;

/// Whether `line`, with rows of `width`, starts with a dot. Only its first plane is looked at.
pub(crate) fn is_first(line: &[f32], width: usize) -> bool {
    let height = line.len() / width / 3;
    let rows: Vec<&[f32]> = line.chunks(width).take(height).collect();
    let Some(&paper) = rows.first().and_then(|row| row.first()) else {
        return false;
    };
    let far = rows
        .iter()
        .flat_map(|row| row.iter())
        .map(|value| (value - paper).abs())
        .fold(0.0, f32::max);
    // From the top, the rows with ink in a column.
    let ink = |x: usize| {
        let rows = rows.iter().enumerate();
        rows.filter(move |(_, row)| {
            row.get(x)
                .is_some_and(|value| (value - paper).abs() > far * IS_INK)
        })
        .map(|(y, _)| y)
    };
    let is_blank = |x: &usize| ink(*x).next().is_none();
    let Some(start) = (0..width).find(|x| !is_blank(x)) else {
        return false;
    };
    let Some(end) = (start..width).find(is_blank) else {
        return false;
    };
    let Some(next) = (end..width).find(|x| !is_blank(x)) else {
        return false;
    };
    let points: Vec<usize> = (start..end).flat_map(ink).collect();
    let (Some(top), Some(bottom)) = (points.iter().min(), points.iter().max()) else {
        return false;
    };
    let part = |size: usize| number(size) / number(height);
    let (across, down) = (part(end - start), part(bottom + 1 - top));
    let is_round = across < down * 1.4 && down < across * 1.4;
    let is_full = part(points.len()) / number(height) > across * down * FULL;
    is_round
        && is_full
        && (SMALLEST..LARGEST).contains(&across)
        && MIDDLE.contains(&part((top + bottom) / 2))
        && part(next - end) > SPACE
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A line of the height the network takes, dark on white, with boxes of ink: from the left, from
    /// the top, across and down.
    fn starts_with_dot(boxes: &[(usize, usize, usize, usize)], colors: (f32, f32)) -> bool {
        const WIDTH: usize = 200;
        const HEIGHT: usize = 48;
        let (paper, ink) = colors;
        let mut plane = vec![paper; WIDTH * HEIGHT];
        for &(left, top, across, down) in boxes {
            for row in plane.chunks_mut(WIDTH).skip(top).take(down) {
                row[left..left + across].fill(ink);
            }
        }
        is_first(&plane.repeat(3), WIDTH)
    }

    const DOT: (usize, usize, usize, usize) = (8, 20, 11, 11);
    const LETTER: (usize, usize, usize, usize) = (40, 10, 20, 27);

    #[test]
    fn a_dot_far_from_the_letters_is_of_a_list() {
        for colors in [(1.0, -1.0), (-0.8, 0.9)] {
            assert!(starts_with_dot(&[DOT, LETTER], colors));
        }
    }

    #[test]
    fn letters_and_other_marks_are_not() {
        let period = (8, 30, 6, 6);
        let dash = (8, 22, 18, 4);
        let close = (24, 10, 20, 27);
        for boxes in [
            &[LETTER][..],
            &[DOT],
            &[DOT, close],
            &[period, LETTER],
            &[dash, LETTER],
            // "O" and "l", with more letters after.
            &[(4, 10, 22, 27), (40, 10, 4, 27)],
            &[(8, 10, 4, 27), LETTER],
            &[],
        ] {
            assert!(!starts_with_dot(boxes, (1.0, -1.0)), "{boxes:?}");
        }
    }
}
