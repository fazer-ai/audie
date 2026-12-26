use audie_inplace::color::Rgba;
use audie_inplace::ink::WordFont;
use audie_inplace::layout::{Outline, Shape, ShapeText};
use audie_inplace::space::{Physical, Rect, Scale};
use audie_user_text::UserText;

use crate::sheet::{Extent, Sheet, best_fit, fill};

const BLUE: Rgba = Rgba::hex(0x0078d7);
const YELLOW: Rgba = Rgba::hex(0xffd60a);
const LIGHT_BLUE: Rgba = Rgba::hex(0x5aa9ff);
const INK: Rgba = Rgba::hex(0x111114);

fn shape(solid: Rgba) -> Shape {
    Shape {
        frame: Rect::new(1.0, 1.0, 54.0, 22.0),
        color: solid.at(0.4),
        radius: 3.0,
        outline: Some(Outline {
            inner: INK,
            outer: YELLOW,
            width: 1.0,
        }),
        text: Some(ShapeText {
            text: UserText::new("palavra"),
            font: WordFont {
                name: String::new(),
                size: 16.0,
                baseline: None,
            },
            word: Rect::new(3.0, 2.0, 50.0, 20.0),
            solid,
            ink: INK,
        }),
    }
}

#[test]
fn a_sheet_covers_the_fractions_of_a_frame() {
    let frame: Rect<Physical> = Rect::new(-10.25, 20.5, 30.0, 10.25);
    let sheet = Sheet::around(&frame);
    assert_eq!(
        sheet,
        Sheet {
            x: -11,
            y: 20,
            width: 31,
            height: 11
        }
    );
    assert_eq!(sheet.origin(&frame), (0.75, 0.5));
}

#[test]
fn the_size_closest_to_the_word_is_taken() {
    let word = Rect::new(0.0, 0.0, 50.0, 20.0);
    let wide = |width| Extent {
        width,
        height: 19.0,
    };
    let set = [wide(50.9), wide(49.9), wide(47.0)];
    assert_eq!(best_fit(&set, word, Scale::ONE), Some(1));
    assert_eq!(best_fit(&[wide(60.0)], word, Scale::ONE), None);
    assert_eq!(best_fit(&[], word, Scale::ONE), None);
}

#[test]
fn a_word_that_lands_is_drawn_centered_on_the_opaque_marker() {
    let shape = shape(YELLOW);
    let extent = Extent {
        width: 46.0,
        height: 16.0,
    };
    let fill = fill(&shape, shape.text.as_ref().map(|t| (t, extent)), BLUE);
    assert_eq!(fill.color, YELLOW);
    assert_eq!(fill.frame, Rect::new(5.0, 2.0, 46.0, 20.0));
    let ink = fill.ink.unwrap();
    assert_eq!((ink.x, ink.y), (5.0, 4.0));
    assert_eq!(fill.outline, None);
}

#[test]
fn a_word_that_does_not_land_keeps_the_translucent_marker() {
    let shape = shape(YELLOW);
    let fill = fill(&shape, None, BLUE);
    assert_eq!((fill.color, fill.frame), (shape.color, shape.frame));
    assert_eq!(fill.ink, None);
}

#[test]
fn a_marker_close_to_the_selection_has_an_outline() {
    let extent = Extent {
        width: 50.0,
        height: 16.0,
    };
    let shape = shape(LIGHT_BLUE);
    let strong = fill(&shape, shape.text.as_ref().map(|t| (t, extent)), BLUE);
    assert_eq!(strong.outline, shape.outline);
    assert_eq!(fill(&shape, None, BLUE).outline, shape.outline);
}
