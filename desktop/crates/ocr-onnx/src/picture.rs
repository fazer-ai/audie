/// A picture in memory, three bytes for each point: red, green and blue.
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    width: usize,
    height: usize,
    points: Vec<u8>,
}

/// Where a line is, which may lean: a corner, and the steps to the next point along the line and
/// down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Slice {
    pub(crate) corner: (f32, f32),
    pub(crate) along: (f32, f32),
    pub(crate) down: (f32, f32),
}

impl Picture {
    /// `None` when there is not one point for each place, or no place.
    #[must_use]
    pub fn new(width: usize, height: usize, points: Vec<u8>) -> Option<Self> {
        let expected = width.checked_mul(height)?.checked_mul(3)?;
        (expected > 0 && points.len() == expected).then_some(Self {
            width,
            height,
            points,
        })
    }

    pub(crate) fn width(&self) -> usize {
        self.width
    }

    pub(crate) fn height(&self) -> usize {
        self.height
    }

    /// The point at a place, and beyond the edge the nearest one.
    pub(crate) fn at(&self, x: i64, y: i64) -> [f32; 3] {
        let inside = |place: i64, size: usize| {
            usize::try_from(place.max(0)).map_or(size - 1, |place| place.min(size - 1))
        };
        let start = (inside(y, self.height) * self.width + inside(x, self.width)) * 3;
        let mut point = [0.0; 3];
        for (color, byte) in point.iter_mut().zip(self.points.iter().skip(start)) {
            *color = f32::from(*byte);
        }
        point
    }

    /// Nothing happens out of the picture.
    pub(crate) fn set(&mut self, x: i64, y: i64, point: [f32; 3]) {
        let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
            return;
        };
        if x < self.width && y < self.height {
            let start = (y * self.width + x) * 3;
            for (byte, color) in self.points.iter_mut().skip(start).zip(point) {
                *byte = shade(color);
            }
        }
    }

    /// Between four points, by how near each one is.
    fn between(&self, x: f32, y: f32) -> [f32; 3] {
        let (left, top) = (x.floor(), y.floor());
        let (right_part, bottom_part) = (x - left, y - top);
        let (left, top) = (whole(left), whole(top));
        let mut mixed = [0.0; 3];
        for (dx, dy, part) in [
            (0, 0, (1.0 - right_part) * (1.0 - bottom_part)),
            (1, 0, right_part * (1.0 - bottom_part)),
            (0, 1, (1.0 - right_part) * bottom_part),
            (1, 1, right_part * bottom_part),
        ] {
            for (sum, color) in mixed.iter_mut().zip(self.at(left + dx, top + dy)) {
                *sum += color * part;
            }
        }
        mixed
    }

    /// `width` by `height` points of a slice, as the networks take them: all of blue, all of green
    /// and all of red. `prepare` gets the color, from 0 to 1, and which of the three it is.
    pub(crate) fn planes(
        &self,
        slice: Slice,
        width: usize,
        height: usize,
        prepare: impl Fn(f32, usize) -> f32,
    ) -> Vec<f32> {
        // Made smaller, a point stands for many. Taking just one of them breaks thin letters.
        let samples = |step: (f32, f32)| step.0.hypot(step.1).ceil().clamp(1.0, 8.0);
        let (across, below) = (samples(slice.along), samples(slice.down));
        let size = width * height;
        let mut planes = vec![0.0; size * 3];
        for index in 0..size {
            let (column, row) = (number(index % width), number(index / width));
            let mut sum = [0.0; 3];
            let mut y = 0.5 / below;
            while y < 1.0 {
                let mut x = 0.5 / across;
                while x < 1.0 {
                    let (along, down) = (column + x, row + y);
                    let point = self.between(
                        slice.corner.0 + slice.along.0 * along + slice.down.0 * down - 0.5,
                        slice.corner.1 + slice.along.1 * along + slice.down.1 * down - 0.5,
                    );
                    for (sum, color) in sum.iter_mut().zip(point) {
                        *sum += color;
                    }
                    x += 1.0 / across;
                }
                y += 1.0 / below;
            }
            for (plane, color) in sum.iter().rev().enumerate() {
                if let Some(value) = planes.get_mut(plane * size + index) {
                    *value = prepare(color / (across * below * 255.0), plane);
                }
            }
        }
        planes
    }
}

#[allow(clippy::cast_possible_truncation, reason = "a place in a picture")]
fn whole(place: f32) -> i64 {
    place as i64
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a color, from 0 to 255"
)]
fn shade(color: f32) -> u8 {
    color as u8
}

#[allow(clippy::cast_precision_loss, reason = "a place in a picture")]
pub(crate) fn number(place: usize) -> f32 {
    place as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_points_have_to_fill_the_picture() {
        assert!(Picture::new(2, 1, vec![0; 6]).is_some());
        assert!(Picture::new(2, 1, vec![0; 5]).is_none());
        assert!(Picture::new(0, 0, Vec::new()).is_none());
        assert!(Picture::new(usize::MAX, 2, Vec::new()).is_none());
    }

    #[test]
    fn the_same_size_gives_the_same_points_in_planes() {
        let picture = Picture::new(2, 1, vec![255, 0, 0, 0, 0, 255]).unwrap();
        let slice = Slice {
            corner: (0.0, 0.0),
            along: (1.0, 0.0),
            down: (0.0, 1.0),
        };
        let planes = picture.planes(slice, 2, 1, |color, _| color);
        assert_eq!(planes, [0.0, 1.0, 0.0, 0.0, 1.0, 0.0]);
    }

    #[test]
    fn a_smaller_picture_is_the_mean_of_its_points() {
        let picture = Picture::new(4, 1, [[0; 3], [255; 3], [0; 3], [255; 3]].concat()).unwrap();
        let slice = Slice {
            corner: (0.0, 0.0),
            along: (4.0, 0.0),
            down: (0.0, 1.0),
        };
        let planes = picture.planes(slice, 1, 1, |color, _| color);
        assert!(planes.iter().all(|value| (value - 0.5).abs() < 0.01));
    }
}
