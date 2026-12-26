//! From the layout of the highlight to the marks that are drawn: whether the word can be drawn again
//! in its own font, what the fill then covers, and where all of it lands on the screen's points.

use audie_inplace::color::{Rgba, needs_outline, solid_needs_outline};
use audie_inplace::ink::{baseline, font_fit, ink_box};
use audie_inplace::layout::{Layout, Outline, Shape, ShapeText};
use audie_inplace::space::{AxPoints, InPanel, Rect, Scale};
use audie_user_text::UserText;

use crate::host::Typefaces;

/// One mark, in the panel's points from its top left corner.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Mark {
    pub frame: Rect<InPanel>,
    pub radius: f64,
    pub fill: Rgba,
    pub outline: Option<Outline>,
    pub word: Option<Word>,
}

/// A word drawn over all of its mark.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Word {
    pub text: UserText,
    pub font: String,
    pub size: f64,
    pub color: Rgba,
    /// From the bottom of the mark.
    pub baseline: f64,
}

/// The layout with its frame on whole points. A window goes to whole points, and one that did not
/// ask for them would carry its shapes along, up to half a point off the text.
pub(crate) fn on_whole_points(layout: &Layout<AxPoints>) -> Layout<AxPoints> {
    let old = layout.frame;
    let (x, y) = (old.x.floor(), old.y.floor());
    let frame = Rect::new(x, y, old.max_x().ceil() - x, old.max_y().ceil() - y);
    let moved =
        |rect: Rect<InPanel>| Rect::new(rect.x + old.x - x, rect.y + old.y - y, rect.w, rect.h);
    let shapes = layout
        .shapes
        .iter()
        .cloned()
        .map(|shape| Shape {
            frame: moved(shape.frame),
            text: shape.text.map(|text| ShapeText {
                word: moved(text.word),
                ..text
            }),
            ..shape
        })
        .collect();
    Layout { frame, shapes }
}

/// What to draw over a text selected in the color `selection`, when that is known.
pub(crate) fn marks(
    shapes: &[Shape],
    selection: Option<Rgba>,
    fonts: &impl Typefaces,
) -> Vec<Mark> {
    shapes
        .iter()
        .map(|shape| {
            let strong = shape.text.as_ref().and_then(|text| strong(text, fonts));
            let mut mark = match strong {
                Some((frame, fill, word)) => Mark {
                    // No more than the word: padded, an opaque fill would hide the punctuation next
                    // to it.
                    frame,
                    fill,
                    word: Some(word),
                    radius: shape.radius,
                    outline: None,
                },
                None => Mark {
                    frame: shape.frame,
                    fill: shape.color,
                    word: None,
                    radius: shape.radius,
                    outline: None,
                },
            };
            mark.outline = shape.outline.filter(|_| {
                selection.is_some_and(|selection| match mark.word {
                    Some(_) => solid_needs_outline(mark.fill, selection),
                    None => needs_outline(mark.fill, selection),
                })
            });
            mark
        })
        .collect()
}

/// The word in the font of the app, with the opaque fill under it, when it lands on the original.
fn strong(text: &ShapeText, fonts: &impl Typefaces) -> Option<(Rect<InPanel>, Rgba, Word)> {
    let (name, size) = (&text.font.name, text.font.size);
    let Some(face) = fonts.face_named(name, size) else {
        tracing::debug!(font = name, "in-place highlight: translucent, no such font");
        return None;
    };
    let width = *fonts.widths(name, size, &[&text.text])?.first()?;
    let line = face.ascent + face.descent + face.leading;
    if !font_fit(width, line, text.word, Scale::ONE) {
        tracing::debug!(
            font = name,
            size,
            width,
            line,
            app = ?text.word,
            "in-place highlight: translucent, the word would not land"
        );
        return None;
    }
    let word = Word {
        text: text.text.clone(),
        font: name.clone(),
        size,
        color: text.ink,
        baseline: text
            .font
            .baseline
            .unwrap_or_else(|| baseline(text.word.h, face.ascent, face.descent)),
    };
    Some((ink_box(text.word, width), text.solid, word))
}
