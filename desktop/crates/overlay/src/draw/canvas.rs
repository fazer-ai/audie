//! Shapes and glyphs on a picture, over tiny-skia.

use audie_inplace::color::Rgba;
use cosmic_text::{SwashContent, SwashImage};
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, PixmapPaint, Stroke,
    Transform,
};

use crate::content::Area;

/// Where the control points of a curve go for it to be a quarter of a circle.
const ARC: f32 = 0.552_285;

/// Shapes are in points from `origin`, which is a pixel. Glyphs are in pixels.
pub(super) struct Canvas {
    pixmap: Pixmap,
    origin: (f32, f32),
    scale: f32,
}

impl Canvas {
    /// `None` for a size there is no picture of: zero, or too large.
    pub(super) fn new(size: (u32, u32), origin: (f32, f32), scale: f32) -> Option<Self> {
        Some(Self {
            pixmap: Pixmap::new(size.0, size.1)?,
            origin,
            scale,
        })
    }

    pub(super) fn scale(&self) -> f32 {
        self.scale
    }

    /// The same canvas moved, in points.
    pub(super) fn shifted(&mut self, x: f32, y: f32, draw: impl FnOnce(&mut Self)) {
        let origin = self.origin;
        self.origin = (
            (origin.0 + x * self.scale).round(),
            (origin.1 + y * self.scale).round(),
        );
        draw(self);
        self.origin = origin;
    }

    /// The pixel a point falls on.
    pub(super) fn pixel(&self, x: f32, y: f32) -> (f32, f32) {
        (
            (self.origin.0 + x * self.scale).round(),
            (self.origin.1 + y * self.scale).round(),
        )
    }

    pub(super) fn fill(&mut self, path: &Path, color: Rgba) {
        let place = self.place();
        self.pixmap
            .fill_path(path, &paint(color), FillRule::EvenOdd, place, None);
    }

    pub(super) fn stroke(&mut self, path: &Path, width: f32, color: Rgba) {
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        let place = self.place();
        self.pixmap
            .stroke_path(path, &paint(color), &stroke, place, None);
    }

    fn place(&self) -> Transform {
        Transform::from_row(
            self.scale,
            0.0,
            0.0,
            self.scale,
            self.origin.0,
            self.origin.1,
        )
    }

    pub(super) fn round(&mut self, area: Area, radius: f32, color: Rgba) {
        if let Some(path) = rounded(area, radius) {
            self.fill(&path, color);
        }
    }

    pub(super) fn glyph(&mut self, image: &SwashImage, x: i32, y: i32, color: Rgba) {
        let ink = tiny_skia_color(color).premultiply().to_color_u8();
        let ink = [ink.red(), ink.green(), ink.blue(), ink.alpha()];
        let (width, height) = (self.pixmap.width() as i32, self.pixmap.height() as i32);
        let line = image.placement.width as i32;
        let pixels = self.pixmap.data_mut();
        let mut put = |index: usize, source: [u8; 4]| {
            let (px, py) = (x + index as i32 % line, y + index as i32 / line);
            if (0..width).contains(&px) && (0..height).contains(&py) {
                let at = (py * width + px) as usize * 4;
                over(&mut pixels[at..at + 4], source);
            }
        };
        match image.content {
            SwashContent::Mask => {
                for (index, covered) in image.data.iter().enumerate() {
                    if *covered > 0 {
                        put(index, ink.map(|channel| part(channel, *covered)));
                    }
                }
            }
            // An emoji. Its colors come with no alpha in them.
            SwashContent::Color | SwashContent::SubpixelMask => {
                for (index, pixel) in image.data.as_chunks::<4>().0.iter().enumerate() {
                    let alpha = part(pixel[3], ink[3]);
                    let [red, green, blue] =
                        [pixel[0], pixel[1], pixel[2]].map(|channel| part(channel, alpha));
                    put(index, [red, green, blue, alpha]);
                }
            }
        }
    }

    /// Draws aside and puts the result over this one, after `finish` had a go at it.
    pub(super) fn aside(&mut self, draw: impl FnOnce(&mut Self), finish: impl FnOnce(&mut Self)) {
        let size = (self.pixmap.width(), self.pixmap.height());
        let Some(mut layer) = Self::new(size, self.origin, self.scale) else {
            return;
        };
        draw(&mut layer);
        finish(&mut layer);
        self.pixmap.draw_pixmap(
            0,
            0,
            layer.pixmap.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }

    /// Multiplies the alpha of each row, by its pixel.
    pub(super) fn fade_rows(&mut self, alpha: impl Fn(f32) -> f32) {
        let row = self.pixmap.width() as usize * 4;
        for (y, pixels) in self.pixmap.data_mut().chunks_exact_mut(row).enumerate() {
            let alpha = (alpha(y as f32 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            match alpha {
                255 => {}
                0 => pixels.fill(0),
                _ => pixels
                    .iter_mut()
                    .for_each(|channel| *channel = part(*channel, alpha)),
            }
        }
    }

    /// Writes each pixel of an empty canvas as black at an alpha.
    pub(super) fn shade(&mut self, alpha: impl Fn(f32, f32) -> f32) {
        let width = self.pixmap.width() as usize;
        for (index, pixel) in self
            .pixmap
            .data_mut()
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .enumerate()
        {
            let (x, y) = ((index % width) as f32 + 0.5, (index / width) as f32 + 0.5);
            pixel[3] = (alpha(x, y).clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }

    pub(super) fn into_pixels(self) -> (u32, u32, Vec<u8>) {
        let (width, height) = (self.pixmap.width(), self.pixmap.height());
        (width, height, self.pixmap.take())
    }
}

pub(super) fn rounded(area: Area, radius: f32) -> Option<Path> {
    let radius = radius.min(area.width / 2.0).min(area.height / 2.0);
    let (left, top) = (area.x, area.y);
    let (right, bottom) = (area.x + area.width, area.y + area.height);
    let curve = radius * (1.0 - ARC);
    let mut path = PathBuilder::new();
    path.move_to(left + radius, top);
    path.line_to(right - radius, top);
    path.cubic_to(right - curve, top, right, top + curve, right, top + radius);
    path.line_to(right, bottom - radius);
    path.cubic_to(
        right,
        bottom - curve,
        right - curve,
        bottom,
        right - radius,
        bottom,
    );
    path.line_to(left + radius, bottom);
    path.cubic_to(
        left + curve,
        bottom,
        left,
        bottom - curve,
        left,
        bottom - radius,
    );
    path.line_to(left, top + radius);
    path.cubic_to(left, top + curve, left + curve, top, left + radius, top);
    path.close();
    path.finish()
}

fn paint(color: Rgba) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(tiny_skia_color(color));
    paint
}

fn tiny_skia_color(color: Rgba) -> Color {
    let channel = |value: f64| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color::from_rgba8(
        channel(color.r),
        channel(color.g),
        channel(color.b),
        channel(color.a),
    )
}

/// `channel` times `alpha`, both of 255.
fn part(channel: u8, alpha: u8) -> u8 {
    ((u32::from(channel) * u32::from(alpha) + 127) / 255) as u8
}

/// Lays a premultiplied color over another.
fn over(under: &mut [u8], source: [u8; 4]) {
    let left = 255 - source[3];
    for (under, source) in under.iter_mut().zip(source) {
        *under = source.saturating_add(part(*under, left));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layer_does_not_change_what_is_drawn() {
        let area = Area {
            x: 2.0,
            y: 2.0,
            width: 12.0,
            height: 8.0,
        };
        let new = || Canvas::new((20, 20), (0.0, 0.0), 1.0).unwrap();
        let color = Rgba::hex(0x5e_6a_d2);
        let (mut direct, mut layered) = (new(), new());
        direct.round(area, 4.0, color);
        layered.aside(|canvas| canvas.round(area, 4.0, color), |_| {});
        assert_eq!(direct.into_pixels(), layered.into_pixels());
    }

    #[test]
    fn an_emoji_keeps_its_colors_and_a_letter_takes_the_ink() {
        let mut image = SwashImage::new();
        image.placement.width = 1;
        image.placement.height = 1;
        let mut draw = |content, data: &[u8]| {
            image.content = content;
            image.data = data.to_vec();
            let mut canvas = Canvas::new((1, 1), (0.0, 0.0), 1.0).unwrap();
            canvas.glyph(&image, 0, 0, Rgba::hex(0xff_00_00));
            // Off the picture, which is no error.
            canvas.glyph(&image, 1, -1, Rgba::hex(0xff_00_00));
            canvas.into_pixels().2
        };
        assert_eq!(
            draw(SwashContent::Color, &[200, 100, 50, 128]),
            [100, 50, 25, 128]
        );
        assert_eq!(draw(SwashContent::Mask, &[128]), [128, 0, 0, 128]);
    }

    #[test]
    fn no_color_is_brighter_than_its_alpha() {
        let mut under = [90, 90, 90, 90];
        over(&mut under, [200, 100, 0, 200]);
        assert!(under[0] <= under[3] && under[3] > 200);
        let mut opaque = [255; 4];
        over(&mut opaque, [0, 0, 0, 255]);
        assert_eq!(opaque, [0, 0, 0, 255]);
    }
}
