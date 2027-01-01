//! From the map of the first network, which says how likely each point is to be text, to the lines.

use crate::picture::{Slice, number};

/// A line of text, which may lean, by its middle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Strip {
    pub(crate) middle: (f32, f32),
    pub(crate) length: f32,
    pub(crate) thickness: f32,
    /// In radians.
    pub(crate) lean: f32,
}

/// The values the network was made with.
const IS_TEXT: f32 = 0.3;
const IS_LINE: f32 = 0.6;
/// The network marks the core of a line, and this is how much there is around it.
const GROWTH: f32 = 1.5;
/// Thinner than this is dust.
const THINNEST: f32 = 3.0;

impl Strip {
    pub(crate) fn scaled(self, by: f32) -> Self {
        Self {
            middle: (self.middle.0 * by, self.middle.1 * by),
            length: self.length * by,
            thickness: self.thickness * by,
            lean: self.lean,
        }
    }

    /// How far a piece is from the middle of this one, along it and down.
    fn distance(&self, piece: &Self) -> (f32, f32) {
        let (sin, cos) = self.lean.sin_cos();
        let (x, y) = (
            piece.middle.0 - self.middle.0,
            piece.middle.1 - self.middle.1,
        );
        (x * cos + y * sin, y * cos - x * sin)
    }

    fn goes_on_in(&self, piece: &Self) -> bool {
        let (along, down) = self.distance(piece);
        let space = along.abs() - (self.length + piece.length) / 2.0;
        // A title beside small letters is not of their line.
        let is_as_large = piece.thickness < self.thickness * 2.0;
        is_as_large && down.abs() < self.thickness * 0.4 && space < self.thickness * SAME_LINE
    }

    /// Both as one, which leans as this one does.
    fn with(&self, piece: &Self) -> Self {
        let (along, down) = self.distance(piece);
        let around = |place: f32, own: f32, other: f32| {
            let start = (-own / 2.0).min(place - other / 2.0);
            let end = (own / 2.0).max(place + other / 2.0);
            (f32::midpoint(start, end), end - start)
        };
        let (along, length) = around(along, self.length, piece.length);
        let (down, thickness) = around(down, self.thickness, piece.thickness);
        let (sin, cos) = self.lean.sin_cos();
        Self {
            middle: (
                self.middle.0 + along * cos - down * sin,
                self.middle.1 + along * sin + down * cos,
            ),
            length,
            thickness,
            lean: self.lean,
        }
    }

    /// The part of the picture it covers, for a picture of `height` points of height. Gives its
    /// width too.
    pub(crate) fn slice(&self, height: usize) -> (Slice, f32) {
        let step = self.thickness / number(height);
        let (sin, cos) = self.lean.sin_cos();
        let (half, up) = (self.length / 2.0, self.thickness / 2.0);
        let slice = Slice {
            corner: (
                self.middle.0 - half * cos + up * sin,
                self.middle.1 - half * sin - up * cos,
            ),
            along: (step * cos, step * sin),
            down: (-step * sin, step * cos),
        };
        (slice, self.length / step)
    }
}

/// Two pieces are of one line when the space between is less than this, in heights of the line.
const SAME_LINE: f32 = 0.3;

/// The lines in a map with rows of `width`, in no order.
pub(crate) fn find(map: &[f32], width: usize) -> Vec<Strip> {
    whole_lines(pieces(map, width))
}

/// Large letters come in words, with specks between them, which would be read as marks.
fn whole_lines(mut pieces: Vec<Strip>) -> Vec<Strip> {
    let mut lines = Vec::new();
    pieces.sort_by(|a, b| a.length.total_cmp(&b.length));
    while let Some(mut line) = pieces.pop() {
        while let Some(index) = pieces.iter().position(|piece| line.goes_on_in(piece)) {
            line = line.with(&pieces.remove(index));
        }
        lines.push(line);
    }
    lines
}

fn pieces(map: &[f32], width: usize) -> Vec<Strip> {
    let height = map.len() / width;
    let mut seen = vec![false; map.len()];
    let mut strips = Vec::new();
    for start in 0..map.len() {
        let points = spot(map, width, height, start, &mut seen);
        if points.is_empty() {
            continue;
        }
        let sum: f32 = points
            .iter()
            .filter_map(|&(x, y)| map.get(y * width + x))
            .sum();
        if sum / number(points.len()) < IS_LINE {
            continue;
        }
        let mut strip = around(&points);
        if strip.thickness < THINNEST {
            continue;
        }
        let growth =
            strip.length * strip.thickness * GROWTH / (2.0 * (strip.length + strip.thickness));
        strip.length += growth * 2.0;
        strip.thickness += growth * 2.0;
        strips.push(strip);
    }
    strips
}

/// The points of text that touch each other, from `start` on. None when it was seen before.
fn spot(
    map: &[f32],
    width: usize,
    height: usize,
    start: usize,
    seen: &mut [bool],
) -> Vec<(usize, usize)> {
    let mut claim = |x: usize, y: usize| {
        let place = y * width + x;
        let is_text = map.get(place).is_some_and(|&value| value > IS_TEXT);
        match seen.get_mut(place) {
            Some(seen) if is_text && !*seen => {
                *seen = true;
                true
            }
            _ => false,
        }
    };
    let first = (start % width, start / width);
    let mut points = Vec::new();
    if claim(first.0, first.1) {
        points.push(first);
    }
    let mut next = 0;
    while let Some(&(x, y)) = points.get(next) {
        for near_y in y.saturating_sub(1)..=(y + 1).min(height - 1) {
            for near_x in x.saturating_sub(1)..=(x + 1).min(width - 1) {
                if claim(near_x, near_y) {
                    points.push((near_x, near_y));
                }
            }
        }
        next += 1;
    }
    points
}

/// The smallest strip around the points.
fn around(points: &[(usize, usize)]) -> Strip {
    let hull = hull(points);
    let mut smallest: Option<Strip> = None;
    for (index, from) in hull.iter().enumerate() {
        let to = hull.get(index + 1).or(hull.first()).unwrap_or(from);
        let mut lean = (to.1 - from.1).atan2(to.0 - from.0);
        // Text goes across: a side that goes down is the short one.
        while lean > std::f32::consts::FRAC_PI_4 {
            lean -= std::f32::consts::FRAC_PI_2;
        }
        while lean < -std::f32::consts::FRAC_PI_4 {
            lean += std::f32::consts::FRAC_PI_2;
        }
        let strip = at(&hull, lean);
        let area = |strip: &Strip| strip.length * strip.thickness;
        if smallest.is_none_or(|smallest| area(&strip) < area(&smallest)) {
            smallest = Some(strip);
        }
    }
    smallest.unwrap_or_else(|| at(&hull, 0.0))
}

/// The strip around the points that leans that much.
fn at(points: &[(f32, f32)], lean: f32) -> Strip {
    let (sin, cos) = lean.sin_cos();
    let (mut along, mut down) = ((f32::MAX, f32::MIN), (f32::MAX, f32::MIN));
    for (x, y) in points {
        let (a, d) = (x * cos + y * sin, y * cos - x * sin);
        along = (along.0.min(a), along.1.max(a));
        down = (down.0.min(d), down.1.max(d));
    }
    let (a, d) = ((along.0 + along.1) / 2.0, (down.0 + down.1) / 2.0);
    Strip {
        middle: (a * cos - d * sin, a * sin + d * cos),
        length: along.1 - along.0,
        thickness: down.1 - down.0,
        lean,
    }
}

/// The corners of the shape around the points, each one taken as a square.
fn hull(points: &[(usize, usize)]) -> Vec<(f32, f32)> {
    let mut corners: Vec<(usize, usize)> = points
        .iter()
        .flat_map(|&(x, y)| [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)])
        .collect();
    corners.sort_unstable();
    corners.dedup();
    let corners: Vec<(f32, f32)> = corners
        .into_iter()
        .map(|(x, y)| (number(x), number(y)))
        .collect();
    let half = |corners: &mut dyn Iterator<Item = &(f32, f32)>| {
        let mut side: Vec<(f32, f32)> = Vec::new();
        for &corner in corners {
            while let [.., a, b] = side.as_slice() {
                let turn = (b.0 - a.0) * (corner.1 - a.1) - (b.1 - a.1) * (corner.0 - a.0);
                if turn > 0.0 {
                    break;
                }
                side.pop();
            }
            side.push(corner);
        }
        // The last one starts the other half.
        side.pop();
        side
    };
    let mut hull = half(&mut corners.iter());
    hull.extend(half(&mut corners.iter().rev()));
    hull
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(rows: &[&str]) -> (Vec<f32>, usize) {
        let value = |c| match c {
            '#' => 0.9,
            '+' => 0.4,
            _ => 0.0,
        };
        let values = rows.iter().flat_map(|row| row.chars().map(value));
        (values.collect(), rows[0].len())
    }

    #[test]
    fn each_spot_is_a_line_with_some_room_around_it() {
        let (map, width) = map(&[
            "............",
            ".######.....",
            ".######.....",
            ".######.....",
            ".######.....",
            "............",
            "........####",
        ]);
        let lines = find(&map, width);
        // The second one is too thin.
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].middle, (4.0, 3.0));
        let growth = 6.0 * 4.0 * 1.5 / 20.0;
        assert!((lines[0].length - 6.0 - 2.0 * growth).abs() < 0.001);
        assert!((lines[0].thickness - 4.0 - 2.0 * growth).abs() < 0.001);
    }

    #[test]
    fn what_only_looks_a_little_like_text_is_not_a_line() {
        let (map, width) = map(&["+++++", "+++++", "+++++", "+++++"]);
        assert_eq!(find(&map, width), []);
    }

    #[test]
    fn a_line_that_leans_is_found_by_its_lean() {
        let width = 60;
        let map: Vec<f32> = (0..width * 40)
            .map(|place| {
                let (x, y) = (number(place % width) - 30.0, number(place / width) - 20.0);
                let (sin, cos) = 0.2_f32.sin_cos();
                let (along, down) = (x * cos + y * sin, y * cos - x * sin);
                f32::from(u8::from(along.abs() < 20.0 && down.abs() < 4.0))
            })
            .collect();
        let lines = find(&map, width);
        assert_eq!(lines.len(), 1);
        assert!((lines[0].lean - 0.2).abs() < 0.04, "{lines:?}");
    }

    #[test]
    fn the_words_of_a_line_are_one_line_and_the_next_column_is_another() {
        let word = |x: f32, y: f32, length: f32, thickness: f32| Strip {
            middle: (x, y),
            length,
            thickness,
            lean: 0.0,
        };
        let lines = whole_lines(vec![
            word(50.0, 20.0, 60.0, 20.0),
            word(110.0, 21.0, 50.0, 18.0),
            word(82.0, 20.0, 1.0, 4.0),
            word(200.0, 20.0, 100.0, 20.0),
            word(50.0, 50.0, 60.0, 20.0),
        ]);
        assert_eq!(
            lines,
            [
                word(200.0, 20.0, 100.0, 20.0),
                word(50.0, 50.0, 60.0, 20.0),
                word(77.5, 20.0, 115.0, 20.0),
            ]
        );
    }

    #[test]
    fn a_slice_starts_at_the_corner_and_keeps_the_shape() {
        let strip = Strip {
            middle: (50.0, 20.0),
            length: 80.0,
            thickness: 20.0,
            lean: 0.0,
        };
        let (slice, width) = strip.slice(40);
        assert_eq!(slice.corner, (10.0, 10.0));
        assert_eq!((slice.along, slice.down), ((0.5, 0.0), (-0.0, 0.5)));
        assert!((width - 160.0).abs() < f32::EPSILON);
    }
}
