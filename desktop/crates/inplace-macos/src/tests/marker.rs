use audie_inplace::color::Rgba;
use audie_inplace::ink::{WordFont, WordText};
use audie_inplace::layout::{Highlight, Layout, layout};
use audie_inplace::palette::{Appearance, HighlightColor, HighlightStyle, colors};
use audie_inplace::space::{AxPoints, Rect, Scale};
use audie_user_text::UserText;

use super::fake::{Fake, Node, face};
use crate::marker::{Mark, marks, on_whole_points};

/// The selection of macOS in light mode.
const SELECTION: Rgba = Rgba::hex(0xb3d7ff);

fn word(rect: Rect<AxPoints>, font: &str, color: HighlightColor) -> Layout<AxPoints> {
    let highlight = Highlight::Word {
        rect,
        mark: colors(color, Appearance::Light).word(HighlightStyle::Marker),
        text: Some(WordText {
            text: UserText::new("lida"),
            font: WordFont {
                name: font.into(),
                size: 16.0,
                baseline: None,
            },
        }),
    };
    layout(&highlight, Scale::ONE).unwrap()
}

fn draw(layout: &Layout<AxPoints>, selection: Option<Rgba>) -> Mark {
    let fake = Fake::new(vec![Node::default()]);
    fake.world().installed = vec![face("Georgia", 0.0), face("Wide", 0.0)];
    let mut marks = marks(&layout.shapes, selection, &fake);
    assert_eq!(marks.len(), 1);
    marks.remove(0)
}

/// "lida" is 40 wide in Georgia here.
const RECT: Rect<AxPoints> = Rect::new(100.0, 50.0, 42.0, 20.0);

#[test]
fn a_word_that_lands_is_drawn_again_over_no_more_than_itself() {
    let layout = word(RECT, "Georgia", HighlightColor::Yellow);
    let mark = draw(&layout, Some(SELECTION));
    let word = mark.word.unwrap();
    // The app's rectangle is 2 wider than the word, which is in the middle of it.
    assert_eq!(mark.frame, Rect::new(4.0, 2.0, 40.0, 20.0));
    assert_eq!(mark.fill, Rgba::hex(0xffd60a));
    assert_eq!(mark.outline, None);
    // 18 of font in 20 of line: one under it, then 4 of descent.
    assert_eq!(word.baseline, 5.0);
    assert_eq!((word.font.as_str(), word.size), ("Georgia", 16.0));
}

#[test]
fn a_word_that_would_not_land_keeps_the_translucent_fill() {
    for font in ["Wide", "Missing"] {
        let layout = word(RECT, font, HighlightColor::Yellow);
        let mark = draw(&layout, Some(SELECTION));
        assert_eq!(mark.word, None, "{font}");
        assert_eq!(mark.frame, layout.shapes[0].frame);
        assert_eq!(mark.fill, Rgba::hex(0xffd60a).at(0.4));
        assert!(mark.outline.is_some(), "it is lost in a light selection");
        assert_eq!(draw(&layout, None).outline, None);
    }
}

#[test]
fn a_blue_marker_is_outlined_over_a_blue_selection() {
    let blue = word(RECT, "Georgia", HighlightColor::Blue);
    assert!(draw(&blue, Some(SELECTION)).outline.is_some());
}

#[test]
fn a_frame_between_points_grows_and_leaves_its_shapes_in_place() {
    let rect = Rect::new(100.25, 50.75, 40.0, 20.0);
    let before = word(rect, "Georgia", HighlightColor::Yellow);
    let after = on_whole_points(&before);
    assert_eq!(after.frame, Rect::new(97.0, 48.0, 47.0, 25.0));
    let shape = &after.shapes[0];
    let text = shape.text.as_ref().unwrap();
    // On screen, where they were.
    assert_eq!(after.frame.x + text.word.x, rect.x);
    assert_eq!(after.frame.y + text.word.y, rect.y);
    assert_eq!(after.frame.x + shape.frame.x, rect.x - 2.0);
    assert_eq!(on_whole_points(&after), after);
}
