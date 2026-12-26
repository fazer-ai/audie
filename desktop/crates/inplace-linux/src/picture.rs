//! The shapes of the highlight as pixels, with no toolkit: they are only rounded boxes and rings.

use audie_inplace::color::{Rgba, needs_outline};
use audie_inplace::layout::{Layout, Outline, Shape};
use audie_inplace::space::Space;

/// A rectangle of whole pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Area {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) w: i32,
    pub(crate) h: i32,
}

impl Area {
    pub(crate) fn union(self, other: Self) -> Self {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        Self {
            x,
            y,
            w: (self.x + self.w).max(other.x + other.w) - x,
            h: (self.y + self.h).max(other.y + other.h) - y,
        }
    }

    pub(crate) fn intersection(self, other: Self) -> Option<Self> {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        let w = (self.x + self.w).min(other.x + other.w) - x;
        let h = (self.y + self.h).min(other.y + other.h) - y;
        (w > 0 && h > 0).then_some(Self { x, y, w, h })
    }
}

/// An image with alpha, premultiplied as X11 wants it: blue, green, red and alpha, one byte each.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Picture {
    pub(crate) area: Area,
    pub(crate) pixels: Vec<u8>,
}

/// Where the pixels are in the units of the layout: `ratio` pixels to a unit, counted from
/// `origin`, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Grid {
    pub(crate) ratio: f64,
    pub(crate) origin: (i32, i32),
}

/// Draws a layout on the grid, over text selected in the color `selection`.
pub(crate) fn draw<S: Space>(layout: &Layout<S>, grid: Grid, selection: Rgba) -> Picture {
    let frame = &layout.frame;
    let left = frame.x * grid.ratio - f64::from(grid.origin.0);
    let top = frame.y * grid.ratio - f64::from(grid.origin.1);
    let area = Area {
        x: left.floor() as i32,
        y: top.floor() as i32,
        w: ((left + frame.w * grid.ratio).ceil() - left.floor()).max(0.0) as i32,
        h: ((top + frame.h * grid.ratio).ceil() - top.floor()).max(0.0) as i32,
    };
    let shapes: Vec<Box> = layout
        .shapes
        .iter()
        .map(|shape| {
            let inset = (left - f64::from(area.x), top - f64::from(area.y));
            Box::new(shape, grid.ratio, inset, selection)
        })
        .collect();
    let mut pixels = Vec::with_capacity(area.w as usize * area.h as usize * 4);
    for y in 0..area.h {
        for x in 0..area.w {
            let at = (f64::from(x) + 0.5, f64::from(y) + 0.5);
            let color = shapes
                .iter()
                .fold(Ink::NONE, |under, shape| shape.over(under, at));
            pixels.extend(color.bytes());
        }
    }
    Picture { area, pixels }
}

/// A shape in pixels of its picture.
struct Box {
    center: (f64, f64),
    half: (f64, f64),
    radius: f64,
    color: Rgba,
    outline: Option<Outline>,
}

impl Box {
    fn new(shape: &Shape, ratio: f64, inset: (f64, f64), selection: Rgba) -> Self {
        let half = (shape.frame.w * ratio / 2.0, shape.frame.h * ratio / 2.0);
        Self {
            center: (
                inset.0 + shape.frame.x * ratio + half.0,
                inset.1 + shape.frame.y * ratio + half.1,
            ),
            half,
            radius: (shape.radius * ratio).min(half.0).min(half.1),
            color: shape.color,
            outline: shape
                .outline
                .filter(|_| needs_outline(shape.color, selection))
                .map(|outline| Outline {
                    width: outline.width * ratio,
                    ..outline
                }),
        }
    }

    /// The distance from a point to the edge, negative inside.
    fn distance(&self, (x, y): (f64, f64)) -> f64 {
        let dx = (x - self.center.0).abs() - (self.half.0 - self.radius);
        let dy = (y - self.center.1).abs() - (self.half.1 - self.radius);
        dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - self.radius
    }

    fn over(&self, under: Ink, at: (f64, f64)) -> Ink {
        let distance = self.distance(at);
        // How much of the pixel is inside a line `past` the edge.
        let inside = |past: f64| (past - distance + 0.5).clamp(0.0, 1.0);
        let filled = under.with(self.color, inside(0.0));
        match &self.outline {
            None => filled,
            Some(o) => filled
                .with(o.inner, inside(0.0) - inside(-o.width))
                .with(o.outer, inside(o.width) - inside(0.0)),
        }
    }
}

/// A color premultiplied by its alpha.
#[derive(Clone, Copy)]
struct Ink([f64; 4]);

impl Ink {
    const NONE: Self = Self([0.0; 4]);

    /// `color` over this, on a part of the pixel.
    fn with(self, color: Rgba, part: f64) -> Self {
        let alpha = color.a * part;
        let over = [color.b * alpha, color.g * alpha, color.r * alpha, alpha];
        let mut out = self.0;
        for (channel, over) in out.iter_mut().zip(over) {
            *channel = over + *channel * (1.0 - alpha);
        }
        Self(out)
    }

    fn bytes(self) -> [u8; 4] {
        self.0.map(|v| (v * 255.0).round() as u8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use audie_inplace::space::{Rect, Stage};

    const RED: Rgba = Rgba::hex(0xff0000);
    /// A selection that a translucent yellow stands out from.
    const DARK: Rgba = Rgba::hex(0x000000);

    fn layout(frame: Rect<Stage>, color: Rgba, radius: f64) -> Layout<Stage> {
        let shape = Shape {
            frame: Rect::new(1.0, 1.0, frame.w - 2.0, frame.h - 2.0),
            color,
            radius,
            outline: None,
            text: None,
        };
        Layout {
            frame,
            shapes: vec![shape],
        }
    }

    fn at(picture: &Picture, x: i32, y: i32) -> [u8; 4] {
        let i = ((y * picture.area.w + x) * 4) as usize;
        picture.pixels[i..i + 4].try_into().unwrap()
    }

    fn grid(ratio: f64, origin: (i32, i32)) -> Grid {
        Grid { ratio, origin }
    }

    #[test]
    fn a_box_fills_its_pixels_and_leaves_the_margin_clear() {
        let layout = layout(Rect::new(110.0, 210.0, 10.0, 6.0), RED.at(0.5), 0.0);
        let picture = draw(&layout, grid(1.0, (100, 200)), DARK);
        assert_eq!(
            picture.area,
            Area {
                x: 10,
                y: 10,
                w: 10,
                h: 6
            }
        );
        assert_eq!(picture.pixels.len(), 10 * 6 * 4);
        assert_eq!(at(&picture, 0, 0), [0, 0, 0, 0]);
        // Premultiplied: half of the red with half of the alpha.
        assert_eq!(at(&picture, 1, 1), [0, 0, 128, 128]);
        assert_eq!(at(&picture, 8, 4), [0, 0, 128, 128]);
        assert_eq!(at(&picture, 9, 5), [0, 0, 0, 0]);
    }

    #[test]
    fn everything_grows_with_the_ratio() {
        let layout = layout(Rect::new(110.0, 210.0, 10.0, 6.0), RED, 0.0);
        let picture = draw(&layout, grid(2.0, (200, 400)), DARK);
        assert_eq!(
            picture.area,
            Area {
                x: 20,
                y: 20,
                w: 20,
                h: 12
            }
        );
        assert_eq!(at(&picture, 1, 1)[3], 0);
        assert_eq!(at(&picture, 2, 2), [0, 0, 255, 255]);
    }

    #[test]
    fn a_place_between_two_pixels_is_shared_by_both() {
        let layout = layout(Rect::new(0.5, 0.0, 10.0, 6.0), RED, 0.0);
        let picture = draw(&layout, grid(1.0, (0, 0)), DARK);
        assert_eq!(picture.area.w, 11);
        assert_eq!(at(&picture, 1, 3)[3], 128);
        assert_eq!(at(&picture, 2, 3)[3], 255);
        assert_eq!(at(&picture, 9, 3)[3], 128);
    }

    #[test]
    fn the_corners_are_round() {
        let layout = layout(Rect::new(0.0, 0.0, 22.0, 22.0), RED, 6.0);
        let picture = draw(&layout, grid(1.0, (0, 0)), DARK);
        assert_eq!(at(&picture, 1, 1)[3], 0);
        assert_eq!(at(&picture, 1, 11)[3], 255);
        assert_eq!(at(&picture, 11, 1)[3], 255);
    }

    #[test]
    fn the_outline_is_drawn_only_where_the_fill_would_vanish() {
        let yellow = Rgba::hex(0xffd60a).at(0.4);
        let mut layout = layout(Rect::new(0.0, 0.0, 20.0, 12.0), yellow, 0.0);
        layout.shapes[0].outline = Some(Outline {
            inner: Rgba::hex(0x000000),
            outer: Rgba::hex(0xffffff),
            width: 1.0,
        });
        let light = Rgba::hex(0xb3d7ff);
        let outlined = draw(&layout, grid(1.0, (0, 0)), light);
        assert_eq!(at(&outlined, 0, 6), [255; 4]);
        assert_eq!(at(&outlined, 1, 6), [0, 0, 0, 255]);
        assert_eq!(at(&outlined, 2, 6)[3], 102);
        let opaque = Shape {
            color: Rgba::hex(0xffd60a),
            ..layout.shapes[0].clone()
        };
        layout.shapes = vec![opaque];
        let plain = draw(&layout, grid(1.0, (0, 0)), DARK);
        assert_eq!(at(&plain, 0, 6), [0; 4]);
        assert_eq!(at(&plain, 1, 6)[3], 255);
    }

    #[test]
    fn areas_join_and_cut() {
        let area = |x, y, w, h| Area { x, y, w, h };
        let (a, b) = (area(0, 0, 10, 10), area(5, 20, 10, 10));
        assert_eq!(a.union(b), area(0, 0, 15, 30));
        assert_eq!(a.intersection(b), None);
        assert_eq!(a.intersection(area(-5, 5, 10, 10)), Some(area(0, 5, 5, 5)));
    }
}
