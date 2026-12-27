use audie_inplace::color::Rgba;
use audie_inplace::ink::WordFont;
use audie_inplace::layout::{Layout, Outline, Shape, ShapeText};
use audie_inplace::space::{Rect, Scale};
use audie_inplace::{PanelFrame, WindowRef};
use audie_user_text::UserText;

use super::super::canvas::Canvas;
use super::super::letters::Letters;
use crate::face::Face;
use crate::sheet::{Extent, Sheet};

const YELLOW: Rgba = Rgba::hex(0xffd60a);
const RED: Rgba = Rgba::hex(0xff0000);
const GREEN: Rgba = Rgba::hex(0x00ff00);
const WORD: &str = "palavra";

fn segoe() -> Face {
    Face::new("Segoe UI".into(), None, false)
}

/// The word as this computer sets it, 20 pixels high.
fn extent(gdi_text: bool) -> Extent {
    Letters::new()
        .unwrap()
        .set(WORD, &segoe(), 20.0, gdi_text)
        .unwrap()
        .extent
}

/// A marker over a word of this size, 4 pixels from the edges of the panel.
fn frame(word: Extent, family: Face) -> PanelFrame<audie_inplace::space::Physical> {
    let word = Rect::new(4.0, 4.0, word.width.ceil(), word.height.ceil());
    PanelFrame {
        layout: Layout {
            frame: Rect::new(50.0, 60.0, word.w + 8.0, word.h + 8.0),
            shapes: vec![Shape {
                frame: word.outset(2.0, 1.0),
                color: YELLOW.at(0.4),
                radius: 3.0,
                outline: None,
                text: Some(ShapeText {
                    text: UserText::new(WORD),
                    font: WordFont {
                        name: family.name(),
                        size: 20.0,
                        baseline: None,
                    },
                    word,
                    solid: YELLOW,
                    ink: Rgba::hex(0x111114),
                }),
            }],
        },
        window: WindowRef::new(()),
        scale: Scale::ONE,
    }
}

struct Painted {
    pixels: Vec<[u8; 4]>,
    width: usize,
    height: usize,
}

impl Painted {
    fn new(frame: &PanelFrame<audie_inplace::space::Physical>, gdi_text: bool) -> Self {
        let mut canvas = Canvas::new().unwrap();
        let sheet = Sheet::around(&frame.layout.frame);
        canvas.paint(frame, sheet, gdi_text).unwrap();
        Self {
            pixels: canvas.pixels(),
            width: sheet.width as usize,
            height: sheet.height as usize,
        }
    }

    /// Blue, green, red and alpha.
    fn at(&self, x: usize, y: usize) -> [u8; 4] {
        self.pixels[y * self.width + x]
    }

    fn middle(&self) -> [u8; 4] {
        self.at(self.width / 2, self.height / 2)
    }
}

#[test]
fn a_word_of_a_missing_font_keeps_the_translucent_marker() {
    let web_font = Face::new("A font no system has".into(), None, false);
    let painted = Painted::new(&frame(extent(false), web_font), false);
    // 40% of the color, multiplied by its alpha.
    let [blue, green, red, alpha] = painted.middle();
    assert_eq!((alpha, red), (102, 102));
    assert!((84..=87).contains(&green) && blue <= 5);
    assert_eq!(painted.at(0, 0), [0; 4]);
    // The corner is round, so it is not all there.
    assert!(painted.at(2, 3)[3] < 102);
}

#[test]
fn a_word_that_lands_is_drawn_on_an_opaque_marker() {
    for gdi_text in [false, true] {
        let painted = Painted::new(&frame(extent(gdi_text), segoe()), gdi_text);
        let (mut dark, mut plain) = (0, 0);
        // The marker is as wide as the text, which is centered in the word. The corners are round.
        for y in 8..painted.height - 8 {
            for x in 6..painted.width - 6 {
                let [blue, green, red, alpha] = painted.at(x, y);
                assert_eq!(alpha, 255, "at {x}, {y}, gdi {gdi_text}");
                dark += usize::from(green < 0x50);
                plain += usize::from([red, green, blue] == [0xff, 0xd6, 0x0a]);
            }
        }
        println!("gdi {gdi_text}: {dark} dark pixels, {plain} plain");
        assert!(dark > 30 && plain > dark, "gdi {gdi_text}");
        assert_eq!(painted.at(0, 0), [0; 4]);
    }
}

#[test]
fn a_word_of_another_width_is_not_drawn_again() {
    let mut wider = extent(false);
    wider.width *= 1.3;
    let painted = Painted::new(&frame(wider, segoe()), false);
    assert_eq!(painted.middle()[3], 102);
}

#[test]
fn the_rings_are_on_each_side_of_the_edge() {
    let mut frame = frame(extent(false), Face::new(String::new(), None, false));
    let shape = &mut frame.layout.shapes[0];
    // No color, which is close to any selection: the outline is drawn.
    shape.color = Rgba::hex(0x7f7f7f).at(0.0);
    shape.outline = Some(Outline {
        inner: RED,
        outer: GREEN,
        width: 1.0,
    });
    let painted = Painted::new(&frame, false);
    let row = painted.height / 2;
    // The shape starts at the third pixel.
    assert_eq!(painted.at(0, row), [0; 4]);
    assert_eq!(painted.at(1, row), [0, 255, 0, 255]);
    assert_eq!(painted.at(2, row), [0, 0, 255, 255]);
    assert_eq!(painted.at(3, row), [0; 4]);
}

#[test]
fn nothing_is_left_of_the_frame_before() {
    let mut frame = frame(extent(false), segoe());
    let sheet = Sheet::around(&frame.layout.frame);
    let mut canvas = Canvas::new().unwrap();
    canvas.paint(&frame, sheet, false).unwrap();
    frame.layout.shapes.clear();
    canvas.paint(&frame, sheet, false).unwrap();
    assert!(canvas.pixels().iter().all(|pixel| *pixel == [0; 4]));
}

#[test]
fn a_line_is_as_tall_as_gdi_makes_it() {
    let letters = Letters::new().unwrap();
    let consolas = Face::new("Consolas".into(), None, false);
    // Measured in Notepad: 18 pixels for a font of 15.
    assert_eq!(letters.line_height(&consolas, 15.0), Some(18.0));
    let missing = Face::new("A font no system has".into(), None, false);
    assert_eq!(letters.line_height(&missing, 15.0), None);
}
