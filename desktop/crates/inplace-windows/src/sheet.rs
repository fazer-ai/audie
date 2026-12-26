//! What the panel paints, in whole pixels, before anything is painted.

use audie_inplace::color::{Rgba, needs_outline, solid_needs_outline};
use audie_inplace::ink::{font_fit, ink_box, ink_x};
use audie_inplace::layout::{Outline, Shape, ShapeText};
use audie_inplace::space::{InPanel, Physical, Rect, Scale};

/// The pixels a panel takes on the desktop. A frame has fractions, a window does not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Sheet {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Sheet {
    pub(crate) fn around(frame: &Rect<Physical>) -> Self {
        let (x, y) = (frame.x.floor(), frame.y.floor());
        Self {
            x: x as i32,
            y: y as i32,
            width: (frame.max_x().ceil() - x) as i32,
            height: (frame.max_y().ceil() - y) as i32,
        }
    }

    /// Where the frame starts in the sheet.
    pub(crate) fn origin(&self, frame: &Rect<Physical>) -> (f64, f64) {
        (frame.x - f64::from(self.x), frame.y - f64::from(self.y))
    }
}

/// The size of a word set in a font: how wide it is and how tall its line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Extent {
    pub width: f64,
    pub height: f64,
}

/// Which of the ways to set a word is the closest to what the app shows, when it lands on it.
pub(crate) fn best_fit(set: &[Extent], word: Rect<InPanel>, scale: Scale) -> Option<usize> {
    let off = |e: &Extent| (e.width - word.w).abs();
    set.iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| off(a).total_cmp(&off(b)))
        .filter(|(_, best)| font_fit(best.width, best.height, word, scale))
        .map(|(at, _)| at)
}

/// A shape, ready to paint.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Fill {
    pub frame: Rect<InPanel>,
    pub color: Rgba,
    pub outline: Option<Outline>,
    /// Where the word is drawn again, and its color.
    pub ink: Option<Ink>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Ink {
    pub x: f64,
    pub y: f64,
    pub color: Rgba,
}

/// The strong marker with the word on it when the word is known to land, the translucent one
/// otherwise. `selection` is the color the system selects text in.
pub(crate) fn fill(shape: &Shape, landed: Option<(&ShapeText, Extent)>, selection: Rgba) -> Fill {
    let outline = |needed: bool| shape.outline.filter(|_| needed);
    match landed {
        Some((text, extent)) => Fill {
            frame: ink_box(text.word, extent.width),
            color: text.solid,
            outline: outline(solid_needs_outline(text.solid, selection)),
            ink: Some(Ink {
                x: text.word.x + ink_x(extent.width, text.word.w),
                // The line box is centered, as a page and an edit control do.
                y: text.word.y + (text.word.h - extent.height) / 2.0,
                color: text.ink,
            }),
        },
        None => Fill {
            frame: shape.frame,
            color: shape.color,
            outline: outline(needs_outline(shape.color, selection)),
            ink: None,
        },
    }
}
