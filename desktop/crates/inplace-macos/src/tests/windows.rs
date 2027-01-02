use audie_inplace::space::{AxPoints, Rect};

use crate::host::{Candidate, DOCK, FLOATING, Front, WindowNumber, candidates};

const SOURCE: Rect<AxPoints> = Rect::new(100.0, 100.0, 400.0, 200.0);

fn front(number: u32, layer: i64, frame: Rect<AxPoints>) -> Front {
    Front {
        window: WindowNumber(number),
        frame,
        layer,
        is_ours: false,
    }
}

#[test]
fn a_window_over_the_text_may_cover_it_and_is_asked_where_they_meet() {
    let menu_bar = front(1, 24, Rect::new(0.0, 0.0, 1000.0, 24.0));
    let above = front(2, 0, Rect::new(300.0, 0.0, 400.0, 200.0));
    let expected = Candidate {
        window: WindowNumber(2),
        frame: above.frame,
        at: (400.0, 150.0),
        after: Some(WindowNumber(1)),
    };
    assert_eq!(candidates(&[menu_bar, above], &SOURCE), [expected]);
    let first = candidates(&[above, menu_bar], &SOURCE);
    assert_eq!(first[0].after, None);
}

#[test]
fn a_floating_window_may_cover_the_text_and_one_of_the_system_does_not() {
    let layers = [FLOATING, DOCK - 1, DOCK, 24, 1000];
    let fronts = layers.map(|layer| front(u32::try_from(layer).unwrap(), layer, SOURCE));
    let found = candidates(&fronts, &SOURCE);
    let found: Vec<u32> = found.iter().map(|found| found.window.0).collect();
    assert_eq!(found, [1, 19]);
}

#[test]
fn what_is_ours_or_beside_the_text_does_not_cover_it() {
    let ours = Front {
        is_ours: true,
        ..front(1, 0, SOURCE)
    };
    let beside = front(2, 0, Rect::new(500.0, 100.0, 400.0, 200.0));
    let over = front(3, 0, SOURCE);
    let found = candidates(&[ours, beside, over], &SOURCE);
    let found: Vec<u32> = found.iter().map(|found| found.window.0).collect();
    assert_eq!(found, [3]);
}
