//! Takes off the line a spelling checker draws under a word. It covers the legs of "ç", "j", "p"
//! and "q", and its points between two words are read as marks.

use crate::lines::Strip;
use crate::picture::{Picture, number};

/// A color this far from grey is of the line. Letters with colored edges are taller than it.
const COLOR: f32 = 80.0;
/// The soft edge of the line, right beside it.
const EDGE: f32 = 12.0;
/// How far a point is from the paper to be of a letter.
const INK: f32 = 40.0;
/// In heights of the line of text. How thick the underline is, how wide it is at least, and how far
/// below the middle it starts. A dash is not that wide, and it is not that low.
const THICKEST: f32 = 0.35;
const NARROWEST: f32 = 0.6;
const LOW: f32 = 0.12;
/// The space between two dots, in the same measure.
const GAP: f32 = 0.25;
/// Less than this of a point showing says nothing.
const HIDDEN: f32 = 0.15;
/// How many rows above the line are looked at for the color of the letters.
const ABOVE: i64 = 5;
/// A line that leans more was not drawn by a program.
const LEVEL: f32 = 0.02;

/// `None` when there is nothing to take off.
pub(crate) fn without(picture: &Picture, strips: &[Strip]) -> Option<Picture> {
    let mut clean: Option<Picture> = None;
    for strip in strips.iter().filter(|strip| strip.lean.abs() < LEVEL) {
        for line in underlines(picture, strip) {
            line.take_off(picture, clean.get_or_insert_with(|| picture.clone()));
        }
    }
    clean
}

/// Where one is, in points of the picture. The ends are the first ones out of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Underline {
    left: i64,
    right: i64,
    top: i64,
    bottom: i64,
}

fn underlines(picture: &Picture, strip: &Strip) -> Vec<Underline> {
    let part = |of: f32| whole(strip.thickness * of);
    let (left, right) = (
        whole(strip.middle.0 - strip.length / 2.0).max(0),
        whole(strip.middle.0 + strip.length / 2.0).min(size(picture.width())),
    );
    let first = whole(strip.middle.1 + strip.thickness * LOW).max(0);
    let last = whole(strip.middle.1 + strip.thickness * 0.75).min(size(picture.height()));
    // For each column, from where to where it has color.
    let colored = |x: i64| {
        let mut rows = (first..last).filter(|&y| color(picture.at(x, y)) > COLOR);
        let top = rows.next()?;
        Some((top, rows.next_back().unwrap_or(top) + 1))
    };
    let mut found: Vec<Underline> = Vec::new();
    for x in left..right {
        let Some((top, bottom)) = colored(x) else {
            continue;
        };
        match found.last_mut() {
            Some(line) if x - line.right <= part(GAP).max(3) => {
                line.right = x + 1;
                line.top = line.top.min(top);
                line.bottom = line.bottom.max(bottom);
            }
            _ => found.push(Underline {
                left: x,
                right: x + 1,
                top,
                bottom,
            }),
        }
    }
    found.retain(|line| {
        line.bottom - line.top <= part(THICKEST).max(3)
            && line.right - line.left >= part(NARROWEST)
            // Colored letters go on above.
            && (line.left..line.right).all(|x| color(picture.at(x, line.top - 2)) <= COLOR)
    });
    found
}

impl Underline {
    /// The dots let the letter show at their edges, so what is under them is worked out from the
    /// three colors. Under the middle of a dot nothing shows, and it gets what is around it.
    fn take_off(self, from: &Picture, to: &mut Picture) {
        // With the soft edge.
        let (top, bottom) = (self.top - 1, self.bottom + 1);
        let (left, right) = (self.left - 1, self.right + 1);
        let paper = middle((left..right).map(|x| from.at(x, bottom)).collect());
        let above = (left..right).flat_map(|x| (1..=ABOVE).map(move |up| from.at(x, top - up)));
        let letter = above.fold(paper, |most, point| {
            if far(point, paper) > far(most, paper) {
                point
            } else {
                most
            }
        });
        if far(letter, paper) < INK {
            return;
        }
        let band = (left..right).flat_map(|x| (top..bottom).map(move |y| from.at(x, y)));
        let line = band.fold(paper, |most, point| {
            if color(point) > color(most) {
                point
            } else {
                most
            }
        });
        let under = |x: i64, y: i64| part_of_letter(from.at(x, y), paper, letter, line);
        for x in left..right {
            for y in top..bottom {
                if color(from.at(x, y)) <= EDGE + color(paper) {
                    continue;
                }
                let part = under(x, y).unwrap_or_else(|| {
                    let ends = [under(x, top - 1), under(x, bottom)].map(Option::unwrap_or_default);
                    let sides = [under(x - 1, y), under(x + 1, y)].map(Option::unwrap_or_default);
                    let through = ends[0].min(ends[1]);
                    through.max(ends[0].min(sides[0].max(sides[1])))
                });
                let mut point = paper;
                for (color, letter) in point.iter_mut().zip(letter) {
                    *color += (letter - *color) * part;
                }
                to.set(x, y, point);
            }
        }
    }
}

/// How much of a point is of a letter, from 0 to 1, when a line may be over it. `None` under a line
/// that hides it.
fn part_of_letter(
    point: [f32; 3],
    paper: [f32; 3],
    letter: [f32; 3],
    line: [f32; 3],
) -> Option<f32> {
    let from_paper = |other: [f32; 3]| {
        let mut apart = other;
        for (color, paper) in apart.iter_mut().zip(paper) {
            *color -= paper;
        }
        apart
    };
    let (point, letter, line) = (from_paper(point), from_paper(letter), from_paper(line));
    let times = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f32>();
    // The point is so much of the line and, of what is left, so much of the letter.
    let size = times(line, line) * times(letter, letter) - times(line, letter).powi(2);
    if size <= f32::EPSILON {
        return Some(0.0);
    }
    let of_line = (times(point, line) * times(letter, letter)
        - times(point, letter) * times(line, letter))
        / size;
    let of_letter = (times(point, letter) * times(line, line)
        - times(point, line) * times(line, letter))
        / size;
    let left = 1.0 - of_line.clamp(0.0, 1.0);
    (left > HIDDEN).then(|| (of_letter / left).clamp(0.0, 1.0))
}

/// How far from grey.
fn color(point: [f32; 3]) -> f32 {
    let [red, green, blue] = point;
    red.max(green).max(blue) - red.min(green).min(blue)
}

fn far(point: [f32; 3], other: [f32; 3]) -> f32 {
    let apart = point.iter().zip(other).map(|(a, b)| (a - b).abs());
    apart.sum::<f32>() / number(3)
}

/// Of each color, the one in the middle.
fn middle(points: Vec<[f32; 3]>) -> [f32; 3] {
    let mut found = [0.0; 3];
    for (index, color) in found.iter_mut().enumerate() {
        let mut all: Vec<f32> = points
            .iter()
            .filter_map(|p| p.get(index))
            .copied()
            .collect();
        all.sort_by(f32::total_cmp);
        *color = all.get(all.len() / 2).copied().unwrap_or_default();
    }
    found
}

#[allow(clippy::cast_possible_truncation, reason = "a place in a picture")]
fn whole(place: f32) -> i64 {
    place.round() as i64
}

fn size(of: usize) -> i64 {
    i64::try_from(of).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAPER: [f32; 3] = [252.0; 3];
    const LETTER: [f32; 3] = [84.0; 3];
    const RED: [f32; 3] = [224.0, 27.0, 36.0];
    /// The line of text is 20 points high.
    const WIDTH: i64 = 60;
    const HEIGHT: i64 = 24;
    /// The leg of a "p" goes down here, through the underline and beyond it.
    const LEG: [i64; 2] = [30, 31];

    fn mixed(under: [f32; 3], over: [f32; 3], part: f32) -> [f32; 3] {
        let mut point = under;
        for (color, over) in point.iter_mut().zip(over) {
            *color += (over - *color) * part;
        }
        point
    }

    fn picture(paint: impl Fn(i64, i64) -> [f32; 3]) -> Picture {
        let bytes = usize::try_from(WIDTH * HEIGHT * 3).unwrap();
        let (width, height) = (WIDTH.try_into().unwrap(), HEIGHT.try_into().unwrap());
        let mut picture = Picture::new(width, height, vec![0; bytes]).unwrap();
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                picture.set(x, y, paint(x, y));
            }
        }
        picture
    }

    /// Letters are stripes that stand on row 14, and a leg goes on to row 18.
    fn letters(x: i64, y: i64) -> [f32; 3] {
        let stands = (6..15).contains(&y) && x % 5 < 2;
        let leg = (6..19).contains(&y) && LEG.contains(&x);
        if stands || leg { LETTER } else { PAPER }
    }

    /// The dots of GTK: three rows, solid in the middle, soft at the sides, and a space.
    fn dots(x: i64, y: i64) -> f32 {
        match (y, x % 4) {
            (15..18, 1) => 1.0,
            (15..18, 0 | 2) => 0.7,
            _ => 0.0,
        }
    }

    fn strip() -> Strip {
        Strip {
            middle: (30.0, 11.0),
            length: 60.0,
            thickness: 20.0,
            lean: 0.0,
        }
    }

    fn after(paint: impl Fn(i64, i64) -> [f32; 3]) -> Option<Picture> {
        without(&picture(paint), &[strip()])
    }

    #[test]
    fn the_underline_goes_and_the_leg_it_covered_stays() {
        let clean = after(|x, y| mixed(letters(x, y), RED, dots(x, y))).unwrap();
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let apart = far(clean.at(x, y), letters(x, y));
                assert!(apart < 3.0, "{x} {y} is {apart} off");
            }
        }
    }

    #[test]
    fn letters_with_no_underline_are_left_alone() {
        assert!(after(letters).is_none());
        // Neither are the ones in color, nor a dash between them.
        assert!(
            after(|x, y| if far(letters(x, y), PAPER) > 0.0 {
                RED
            } else {
                PAPER
            })
            .is_none()
        );
        let dash = |x: i64, y: i64| (12..14).contains(&y) && (20..30).contains(&x);
        assert!(after(|x, y| if dash(x, y) { RED } else { PAPER }).is_none());
    }

    #[test]
    fn a_line_that_leans_is_of_a_photo() {
        let picture = picture(|x, y| mixed(letters(x, y), RED, dots(x, y)));
        let leans = Strip {
            lean: 0.1,
            ..strip()
        };
        assert!(without(&picture, &[leans]).is_none());
    }
}
