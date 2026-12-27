use audie_inplace::space::Rect;

use super::fake::{Fake, Node};
use crate::view;

fn node(role: &'static str, parent: Option<usize>, y: f64, h: f64) -> Node {
    Node {
        role,
        parent,
        frame: Rect::new(100.0, y, 700.0, h),
        ..Node::default()
    }
}

#[test]
fn a_text_shows_through_every_scroll_area_around_it() {
    let fake = Fake::new(vec![
        node("AXScrollArea", None, 0.0, 10.0),
        node("AXWindow", Some(0), 100.0, 500.0),
        node("AXScrollArea", Some(1), 132.0, 600.0),
        node("AXGroup", Some(2), 0.0, 1.0),
        node("AXTextArea", Some(3), -1000.0, 3000.0),
    ]);
    let bounds = view::bounds(&fake, &4);
    assert_eq!(
        bounds.element,
        Some(Rect::new(100.0, -1000.0, 700.0, 3000.0))
    );
    // Cut by the scroll area and the window, not by a group nor by what is above the window.
    assert_eq!(bounds.visible, Some(Rect::new(100.0, 132.0, 700.0, 468.0)));
    assert_eq!(bounds.screens.len(), 1);
}

#[test]
fn a_text_scrolled_all_the_way_out_shows_nothing() {
    let fake = Fake::new(vec![
        node("AXScrollArea", None, 100.0, 300.0),
        node("AXTextArea", Some(0), 900.0, 50.0),
    ]);
    assert!(view::bounds(&fake, &1).visible.unwrap().is_empty());
}
