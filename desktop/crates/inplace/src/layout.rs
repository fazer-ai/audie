//! What the panel draws, from where the word is: its own frame and the shapes
//! inside it.

use audie_user_text::UserText;

use crate::color::Rgba;
use crate::ink::{WordFont, WordText};
use crate::space::{InPanel, Rect, Scale, Space};

/// Padding of a line or a word fill past its text, in points.
const LINE_PAD: (f64, f64) = (2.0, 1.0);
/// Corner radius of a fill, in points.
const RADIUS: f64 = 3.0;
/// Room the panel leaves around its shapes, for the outer ring of an outline
/// and a word set a little wider than its rectangle, in points.
const MARGIN: f64 = 1.0;
/// How far up from the bottom of the word the underline starts, in points.
const BAR_OVERLAP: f64 = 1.0;

/// How a word is drawn. Sizes are in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WordMark {
    /// A rounded fill over the word, with the outline it takes over a
    /// selection of a close hue. `solid` and `ink` are the strong marker,
    /// drawn when the word's font is known; `color` is the translucent fill
    /// otherwise.
    Fill {
        color: Rgba,
        outline: Outline,
        solid: Rgba,
        ink: Rgba,
    },
    /// A bar under the word.
    Bar { color: Rgba, thickness: f64 },
}

/// A two tone outline: `inner` on the shape's edge, `outer` around it, each
/// `width` wide. One of the two stands out of whatever is under it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Outline {
    pub inner: Rgba,
    pub outer: Rgba,
    pub width: f64,
}

/// What is highlighted at a moment of the read. There is one highlight at a
/// time: a word reads clearer alone than over a shaded sentence.
#[derive(Debug, Clone, PartialEq)]
#[expect(
    clippy::large_enum_variant,
    reason = "one at a time, made and drawn at once: a box would only add an allocation per frame"
)]
pub enum Highlight<S: Space> {
    Word {
        rect: Rect<S>,
        mark: WordMark,
        /// The word as the app has it, in its font, for the strong marker.
        text: Option<WordText>,
    },
    /// One rectangle per line, when no word is wanted (word highlight off, or a
    /// chunk rewritten by the LLM).
    Sentence { lines: Vec<Rect<S>>, fill: Rgba },
    /// Between two timed words (a pause, punctuation): nothing, rather than the
    /// sentence flashing in.
    Gap,
}

/// The panel's frame on screen and the shapes inside it, all in units of the
/// space `S`.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout<S: Space> {
    pub frame: Rect<S>,
    pub shapes: Vec<Shape>,
}

/// One shape of the highlight, in the panel's own coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub frame: Rect<InPanel>,
    pub color: Rgba,
    pub radius: f64,
    /// Drawn around the shape when its color is close to the system selection
    /// color, which the panel reads at draw time (see
    /// [`needs_outline`](crate::color::needs_outline)).
    pub outline: Option<Outline>,
    /// The strong marker: the word drawn again on an opaque fill. The panel
    /// draws it only when the word, set in its font, lands on the app's
    /// rectangle ([`font_fit`](crate::ink::font_fit)), and keeps the
    /// translucent `color` otherwise.
    pub text: Option<ShapeText>,
}

/// The word to draw on the opaque marker.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapeText {
    pub text: UserText,
    pub font: WordFont,
    /// The word's own rectangle, with no padding.
    pub word: Rect<InPanel>,
    /// The marker's fill under the text, opaque.
    pub solid: Rgba,
    pub ink: Rgba,
}

/// The panel and its shapes for a highlight, `None` when there is nothing to
/// draw.
pub fn layout<S: Space>(highlight: &Highlight<S>, scale: Scale) -> Option<Layout<S>> {
    let padded = |r: &Rect<S>| r.outset(scale.of(LINE_PAD.0), scale.of(LINE_PAD.1));
    let around = |shapes: Rect<S>| shapes.outset(scale.of(MARGIN), scale.of(MARGIN));
    match highlight {
        Highlight::Word { rect, mark, text } => Some(match *mark {
            WordMark::Fill {
                color,
                outline,
                solid,
                ink,
            } => {
                let fill = padded(rect);
                let frame = around(fill);
                Layout {
                    frame,
                    shapes: vec![Shape {
                        frame: fill.inside(&frame),
                        color,
                        radius: scale.of(RADIUS),
                        outline: Some(Outline {
                            width: scale.of(outline.width),
                            ..outline
                        }),
                        text: text.as_ref().map(|t| ShapeText {
                            text: t.text.clone(),
                            font: t.font.clone(),
                            word: rect.inside(&frame),
                            solid,
                            ink,
                        }),
                    }],
                }
            }
            WordMark::Bar { color, thickness } => {
                let thickness = scale.of(thickness);
                let top = rect.max_y() - scale.of(BAR_OVERLAP);
                let bar = Rect::new(rect.x, top, rect.w, thickness);
                let frame = around(bar);
                Layout {
                    frame,
                    shapes: vec![plain(bar.inside(&frame), color, thickness / 2.0)],
                }
            }
        }),
        Highlight::Sentence { lines, fill } => {
            let lines: Vec<Rect<S>> = lines.iter().map(padded).collect();
            let frame = around(lines.iter().copied().reduce(|a, b| a.union(&b))?);
            let shapes = lines
                .iter()
                .map(|line| plain(line.inside(&frame), *fill, scale.of(RADIUS)))
                .collect();
            Some(Layout { frame, shapes })
        }
        Highlight::Gap => None,
    }
}

/// A shape with no outline and no text.
fn plain(frame: Rect<InPanel>, color: Rgba, radius: f64) -> Shape {
    Shape {
        frame,
        color,
        radius,
        outline: None,
        text: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::space::{AxPoints, Physical};

    const TINT: Rgba = Rgba {
        r: 0.25,
        g: 0.6,
        b: 1.0,
        a: 0.12,
    };
    const SOLID: Rgba = Rgba::hex(0xffd60a);
    const INK: Rgba = Rgba::hex(0x111114);
    const OUTLINE: Outline = Outline {
        inner: Rgba::hex(0x000000),
        outer: Rgba::hex(0xffffff),
        width: 1.0,
    };
    const FILL: WordMark = WordMark::Fill {
        color: SOLID.at(0.4),
        outline: OUTLINE,
        solid: SOLID,
        ink: INK,
    };

    fn word<S: Space>(mark: WordMark, text: Option<WordText>) -> Highlight<S> {
        Highlight::Word {
            rect: Rect::new(150.0, 100.0, 40.0, 14.0),
            mark,
            text,
        }
    }

    #[test]
    fn the_layout_places_the_word_inside_the_panel() {
        let layout = layout(&word::<AxPoints>(FILL, None), Scale::ONE).unwrap();
        // The word padded by 2 and 1, the panel by one more point (room for
        // the outer ring of the outline).
        assert_eq!(layout.frame, Rect::new(147.0, 98.0, 46.0, 18.0));
        assert_eq!(layout.shapes.len(), 1);
        assert_eq!(layout.shapes[0].frame, Rect::new(1.0, 1.0, 44.0, 16.0));
        assert_eq!(layout.shapes[0].color, SOLID.at(0.4));
        assert_eq!(layout.shapes[0].outline, Some(OUTLINE));
        // No font from the app: nothing to redraw, the translucent fill.
        assert_eq!(layout.shapes[0].text, None);
    }

    #[test]
    fn the_strong_marker_carries_the_word_at_its_own_place_in_the_panel() {
        let font = WordFont {
            name: "Helvetica".into(),
            size: 12.0,
            baseline: None,
        };
        let text = WordText {
            text: UserText::new("lugar"),
            font: font.clone(),
        };
        let layout = layout(&word::<AxPoints>(FILL, Some(text)), Scale::ONE).unwrap();
        let text = layout.shapes[0].text.clone().unwrap();
        assert_eq!(text.text.expose(), "lugar");
        assert_eq!(text.font, font);
        assert_eq!((text.solid, text.ink), (SOLID, INK));
        // The fill is padded by 2 and 1, the word inside it is not: 3 points in
        // from the panel's left, 2 down from its top.
        assert_eq!(layout.shapes[0].frame, Rect::new(1.0, 1.0, 44.0, 16.0));
        assert_eq!(text.word, Rect::new(3.0, 2.0, 40.0, 14.0));
    }

    #[test]
    fn with_no_word_each_line_of_the_sentence_takes_the_fill() {
        let lines: Vec<Rect<AxPoints>> = vec![
            Rect::new(100.0, 100.0, 200.0, 14.0),
            Rect::new(100.0, 114.0, 120.0, 14.0),
        ];
        let sentence = Highlight::Sentence { lines, fill: TINT };
        let layout = layout(&sentence, Scale::ONE).unwrap();
        assert_eq!(layout.frame, Rect::new(97.0, 98.0, 206.0, 32.0));
        assert_eq!(layout.shapes.len(), 2);
        // The second line is under the first: `y` grows down in the panel too.
        assert_eq!(layout.shapes[0].frame, Rect::new(1.0, 1.0, 204.0, 16.0));
        assert_eq!(layout.shapes[1].frame, Rect::new(1.0, 15.0, 124.0, 16.0));
        assert!(
            layout
                .shapes
                .iter()
                .all(|s| s.color == TINT && s.outline.is_none())
        );
    }

    #[test]
    fn the_underline_is_a_bar_under_the_word() {
        let bar = WordMark::Bar {
            color: TINT,
            thickness: 3.0,
        };
        let layout = layout(&word::<AxPoints>(bar, None), Scale::ONE).unwrap();
        // The bar from y 113 to 116, the panel one point around it.
        assert_eq!(layout.frame, Rect::new(149.0, 112.0, 42.0, 5.0));
        assert_eq!(layout.shapes[0].frame, Rect::new(1.0, 1.0, 40.0, 3.0));
        assert_eq!(layout.shapes[0].radius, 1.5);
    }

    #[test]
    fn the_fixed_sizes_grow_with_the_scale_and_the_word_does_not() {
        let double = Scale::new(2.0);
        let filled = layout(&word::<Physical>(FILL, None), double).unwrap();
        assert_eq!(filled.frame, Rect::new(144.0, 96.0, 52.0, 22.0));
        assert_eq!(filled.shapes[0].frame, Rect::new(2.0, 2.0, 48.0, 18.0));
        assert_eq!(filled.shapes[0].radius, 6.0);
        assert_eq!(filled.shapes[0].outline.unwrap().width, 2.0);
        let bar = WordMark::Bar {
            color: TINT,
            thickness: 3.0,
        };
        let underlined = layout(&word::<Physical>(bar, None), double).unwrap();
        assert_eq!(underlined.shapes[0].frame, Rect::new(2.0, 2.0, 40.0, 6.0));
        assert_eq!(underlined.frame.y, 110.0);
    }

    #[test]
    fn nothing_to_draw_is_no_layout() {
        assert_eq!(layout::<AxPoints>(&Highlight::Gap, Scale::ONE), None);
        let empty: Highlight<AxPoints> = Highlight::Sentence {
            lines: Vec::new(),
            fill: TINT,
        };
        assert_eq!(layout(&empty, Scale::ONE), None);
    }
}
