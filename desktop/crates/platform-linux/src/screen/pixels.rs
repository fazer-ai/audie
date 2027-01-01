//! What is drawn on the window the person chooses on.

use audie_platform::area::Area;

use super::Picture;

/// Four bytes for each point, as the X server takes them: blue, green, red and nothing.
const POINT: usize = 4;

/// The picture of the screen made to fit a window as large as the screen. They are of the same size
/// unless the screen has a scale, which the two do not count in the same way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Stretch {
    picture: (usize, usize),
    window: (usize, usize),
}

impl Stretch {
    /// `None` when one of them has no size.
    pub(crate) fn new(picture: &Picture, window: (usize, usize)) -> Option<Self> {
        let picture = (picture.width, picture.height);
        let sides = [picture.0, picture.1, window.0, window.1];
        sides
            .iter()
            .all(|side| *side > 0)
            .then_some(Self { picture, window })
    }

    /// The picture as it is, and the darker one that is around the area.
    pub(crate) fn pixels(&self, picture: &Picture) -> (Vec<u8>, Vec<u8>) {
        let size = self.window.0 * self.window.1 * POINT;
        let (mut bright, mut dark) = (Vec::with_capacity(size), Vec::with_capacity(size));
        for y in 0..self.window.1 {
            let row = y * self.picture.1 / self.window.1 * self.picture.0;
            for x in 0..self.window.0 {
                let start = (row + x * self.picture.0 / self.window.0) * 3;
                let point = picture.points.get(start..start + 3);
                let (red, green, blue) = match point {
                    Some(&[red, green, blue]) => (red, green, blue),
                    _ => (0, 0, 0),
                };
                bright.extend([blue, green, red, 0]);
                dark.extend([blue / 2, green / 2, red / 2, 0]);
            }
        }
        (bright, dark)
    }

    /// The part of the picture under an area of the window. A point that is only touched counts.
    pub(crate) fn on_picture(&self, area: Area) -> Option<Area> {
        let side = |start: i32, length: i32, window: usize, picture: usize| {
            let start = usize::try_from(start).ok()?;
            let end = start + usize::try_from(length).ok()?;
            let first = start * picture / window;
            let last = (end * picture).div_ceil(window).min(picture);
            let length = last.checked_sub(first)?;
            Some((i32::try_from(first).ok()?, i32::try_from(length).ok()?))
        };
        let (left, width) = side(area.left, area.width, self.window.0, self.picture.0)?;
        let (top, height) = side(area.top, area.height, self.window.1, self.picture.1)?;
        Some(Area {
            left,
            top,
            width,
            height,
        })
    }
}

/// What of `whole` is out of `hole`, so that nothing is drawn twice and flickers.
pub(crate) fn around(whole: Area, hole: Option<Area>) -> Vec<Area> {
    let sides = |area: Area| {
        let (right, bottom) = (area.left + area.width, area.top + area.height);
        (area.left, area.top, right, bottom)
    };
    let (left, top, right, bottom) = sides(whole);
    let (hole_left, hole_top, hole_right, hole_bottom) =
        hole.map_or((left, bottom, right, bottom), sides);
    let (upper, lower) = (
        hole_top.clamp(top, bottom),
        hole_bottom
            .clamp(top, bottom)
            .max(hole_top.clamp(top, bottom)),
    );
    let (inner_left, inner_right) = (
        hole_left.clamp(left, right),
        hole_right
            .clamp(left, right)
            .max(hole_left.clamp(left, right)),
    );
    [
        (left, top, right, upper),
        (left, upper, inner_left, lower),
        (inner_right, upper, right, lower),
        (left, lower, right, bottom),
    ]
    .into_iter()
    .map(|(left, top, right, bottom)| Area {
        left,
        top,
        width: right - left,
        height: bottom - top,
    })
    .filter(|area| area.width > 0 && area.height > 0)
    .collect()
}
