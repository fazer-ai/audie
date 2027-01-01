//! The picture of a content at a moment. Pure: the same input is the same picture.

mod canvas;
mod icons;
#[cfg(test)]
mod tests;

use audie_inplace::color::Rgba;
use audie_inplace::layout::WordMark;
use audie_inplace::palette;

use canvas::Canvas;

use crate::content::{
    Button, Content, Face, Item, METER_BAR, PASSAGE_LINES, PassageArea, RADIUS, Tint,
};
use crate::stage::Frame;
use crate::text::{Block, Fonts};
use crate::theme::{Theme, theme};
use crate::view::Look;
use crate::window::{Area, Picture};

/// The room around the bar, for its shadow.
const MARGIN: f32 = 20.0;
const SHADOW_REACH: f32 = 16.0;
/// The light comes from above.
const SHADOW_DROP: f32 = 3.0;
/// How far the bar comes from when it appears.
const RISE: f32 = 6.0;
/// The height over which a line that goes on out of sight fades.
const EDGE_FADE: f32 = 5.0;
const MARK_RADIUS: f32 = 3.0;
/// Past the word on each side. Less than a space, so it does not touch the next one.
const MARK_PAD: f32 = 1.5;

/// A picture, and where the content is in it.
pub(crate) struct Drawn {
    pub picture: Picture,
    /// The top left corner of the content, in pixels.
    pub origin: (f32, f32),
}

/// `None` for a size there is no picture of.
pub(crate) fn draw(
    content: &Content,
    frame: &Frame,
    look: &Look,
    scale: f32,
    fonts: &mut Fonts,
) -> Option<Drawn> {
    let theme = theme(look.appearance);
    let size = (
        ((frame.room.0 + 2.0 * MARGIN) * scale).ceil(),
        ((frame.room.1 + 2.0 * MARGIN) * scale).ceil(),
    );
    // The bar keeps to the edges of the screen it is on while its size changes, and comes from the
    // nearest one above or below.
    let (across, down) = (look.spot.across.share(), look.spot.down.share());
    let away = (1.0 - frame.presence) * RISE * (down * 2.0 - 1.0);
    let left = MARGIN + (frame.room.0 - frame.width) * across;
    let top = MARGIN + (frame.room.1 - frame.height) * down + away;
    let corner = ((left * scale).round(), (top * scale).round());
    let mut canvas = Canvas::new((size.0 as u32, size.1 as u32), corner, scale)?;
    let bar = Area {
        x: 0.0,
        y: 0.0,
        width: frame.width,
        height: frame.height,
    };
    surface(&mut canvas, bar, corner, theme);

    let shift = (
        (frame.width - content.width) / 2.0,
        (frame.height - content.height) / 2.0,
    );
    let origin = canvas.pixel(shift.0, shift.1);
    let mut items = |canvas: &mut Canvas| {
        canvas.shifted(shift.0, shift.1, |canvas| {
            for item in &content.items {
                draw_item(canvas, item, frame, look, theme, fonts);
            }
        });
    };
    if frame.fade < 1.0 {
        canvas.aside(items, |layer| layer.fade_rows(|_| frame.fade));
    } else {
        items(&mut canvas);
    }
    if frame.presence < 1.0 {
        canvas.fade_rows(|_| frame.presence);
    }
    let (width, height, pixels) = canvas.into_pixels();
    Some(Drawn {
        picture: Picture {
            width,
            height,
            pixels,
        },
        origin,
    })
}

fn surface(canvas: &mut Canvas, bar: Area, corner: (f32, f32), theme: &Theme) {
    let scale = canvas.scale();
    let radius = RADIUS.min(bar.height / 2.0);
    let middle = (
        corner.0 + bar.width * scale / 2.0,
        corner.1 + (bar.height / 2.0 + SHADOW_DROP) * scale,
    );
    let half = (
        (bar.width / 2.0 - radius) * scale,
        (bar.height / 2.0 - radius) * scale,
    );
    canvas.shade(|x, y| {
        let (dx, dy) = (
            ((x - middle.0).abs() - half.0).max(0.0),
            ((y - middle.1).abs() - half.1).max(0.0),
        );
        let distance = dx.hypot(dy) / scale - radius;
        let left = (1.0 - distance.max(0.0) / SHADOW_REACH).max(0.0);
        theme.shadow * left * left * left
    });
    canvas.round(bar, RADIUS, theme.surface);
    // The hairline is one pixel on any screen, inside of the shape.
    let line = 1.0 / scale;
    let inner = Area {
        x: bar.x + line / 2.0,
        y: bar.y + line / 2.0,
        width: bar.width - line,
        height: bar.height - line,
    };
    if let Some(path) = canvas::rounded(inner, RADIUS - line / 2.0) {
        canvas.stroke(&path, line, theme.border);
    }
}

fn draw_item(
    canvas: &mut Canvas,
    item: &Item,
    frame: &Frame,
    look: &Look,
    theme: &Theme,
    fonts: &mut Fonts,
) {
    match item {
        Item::Icon(icon, tint, area) => icons::draw(canvas, *icon, *area, color(theme, *tint)),
        Item::Label(block, area) => draw_text(canvas, block, *area, theme.text, fonts),
        Item::Meter(area) => draw_meter(canvas, *area, &frame.meter, theme.accent),
        Item::Dots(area) => {
            for (dot, light) in frame.dots.iter().enumerate() {
                let dot = Area {
                    x: area.x + dot as f32 * (area.width - area.height) / 2.0,
                    width: area.height,
                    ..*area
                };
                canvas.round(dot, area.height / 2.0, dim(theme.accent, *light));
            }
        }
        Item::Rule(area) => canvas.round(*area, 0.0, theme.border),
        Item::Button(button) => draw_button(canvas, button, frame, theme, fonts),
        Item::Passage(passage) => draw_passage(canvas, passage, frame, look, theme, fonts),
    }
}

fn draw_text(canvas: &mut Canvas, block: &Block, area: Area, ink: Rgba, fonts: &mut Fonts) {
    let origin = canvas.pixel(area.x, area.y);
    block.glyphs(fonts, origin, 0..block.lines, None, |image, x, y, _| {
        canvas.glyph(image, x, y, ink);
    });
}

fn draw_meter(canvas: &mut Canvas, area: Area, bars: &[f32], ink: Rgba) {
    for (index, level) in bars.iter().enumerate() {
        let height = METER_BAR + (area.height - METER_BAR) * level;
        let bar = Area {
            x: area.x + index as f32 * METER_BAR * 2.0,
            y: area.y + (area.height - height) / 2.0,
            width: METER_BAR,
            height,
        };
        canvas.round(bar, METER_BAR / 2.0, ink);
    }
}

fn draw_button(
    canvas: &mut Canvas,
    button: &Button,
    frame: &Frame,
    theme: &Theme,
    fonts: &mut Fonts,
) {
    let area = button.area;
    let hover = frame.hover == Some(button.action);
    let pressed = hover && frame.pressed == Some(button.action);
    let ink = |color: Rgba| if pressed { dim(color, 0.6) } else { color };
    let round = area.height / 2.0;
    match &button.face {
        Face::Quiet(icon) => {
            if hover {
                canvas.round(area, round, theme.hover);
            }
            let color = if hover { theme.text } else { theme.muted };
            icons::draw(canvas, *icon, area, ink(color));
        }
        Face::Strong(icon) => {
            let fill = if hover {
                theme.accent_solid_hover
            } else {
                theme.accent_solid
            };
            canvas.round(area, round, fill);
            icons::draw(canvas, *icon, area, ink(theme.accent_foreground));
        }
        Face::Label(block) => {
            let fill = if hover {
                theme.accent_solid_hover
            } else {
                theme.accent_solid
            };
            canvas.round(area, round, fill);
            let scale = canvas.scale();
            let (width, height) = (block.width / scale, block.line_height / scale);
            let text = Area {
                x: area.x + (area.width - width) / 2.0,
                y: area.y + (area.height - height) / 2.0,
                width,
                height,
            };
            draw_text(canvas, block, text, ink(theme.accent_foreground), fonts);
        }
    }
}

fn draw_passage(
    canvas: &mut Canvas,
    passage: &PassageArea,
    frame: &Frame,
    look: &Look,
    theme: &Theme,
    fonts: &mut Fonts,
) {
    let (block, area) = (&passage.block, passage.area);
    let scale = canvas.scale();
    let corner = canvas.pixel(area.x, area.y);
    let scrolled = (frame.scroll * block.line_height).round();
    let origin = (corner.0, corner.1 - scrolled);
    let first = frame.scroll as usize;
    let lines = first..(first + PASSAGE_LINES + 1).min(block.lines);
    let mark = palette::colors(look.mark.1, look.appearance).word(look.mark.0);
    let marked_ink = match mark {
        WordMark::Fill { ink, .. } => ink,
        WordMark::Bar { .. } => theme.text,
    };

    let text = |canvas: &mut Canvas| {
        for piece in frame.word.iter().flat_map(|word| block.marks(word)) {
            let line = area.y + (piece.line as f32 * block.line_height - scrolled) / scale;
            let place = Area {
                x: area.x + piece.x / scale,
                y: line,
                width: piece.width / scale,
                height: block.line_height / scale,
            };
            draw_mark(canvas, place, mark);
        }
        block.glyphs(
            fonts,
            origin,
            lines,
            frame.word.as_ref(),
            |image, x, y, marked| {
                canvas.glyph(image, x, y, if marked { marked_ink } else { theme.text });
            },
        );
    };
    let hidden_below = block.lines as f32 - PASSAGE_LINES as f32 - frame.scroll;
    let (top, bottom) = (corner.1, corner.1 + area.height * scale);
    let ramp = EDGE_FADE * scale;
    canvas.aside(text, |layer| {
        layer.fade_rows(|y| {
            // Full where there is nothing more on that side, so the first line is not dimmed.
            let above = ((y - top) / ramp).max(1.0 - frame.scroll);
            let below = ((bottom - y) / ramp).max(1.0 - hidden_below);
            if y < top || y > bottom {
                0.0
            } else {
                above.min(below)
            }
        });
    });
}

fn draw_mark(canvas: &mut Canvas, word: Area, mark: WordMark) {
    match mark {
        WordMark::Fill { solid, .. } => {
            let fill = Area {
                x: word.x - MARK_PAD,
                y: word.y + 1.0,
                width: word.width + 2.0 * MARK_PAD,
                height: word.height - 2.0,
            };
            canvas.round(fill, MARK_RADIUS, solid);
        }
        WordMark::Bar { color, thickness } => {
            let thickness = thickness as f32;
            let bar = Area {
                y: word.y + word.height - thickness,
                height: thickness,
                ..word
            };
            canvas.round(bar, thickness / 2.0, color);
        }
    }
}

fn color(theme: &Theme, tint: Tint) -> Rgba {
    match tint {
        Tint::Muted => theme.muted,
        Tint::Accent => theme.accent,
        Tint::Success => theme.success,
        Tint::Error => theme.error,
    }
}

fn dim(color: Rgba, by: f32) -> Rgba {
    color.at(color.a * f64::from(by))
}
