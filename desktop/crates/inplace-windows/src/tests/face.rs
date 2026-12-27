use audie_inplace::space::Scale;

use crate::face::{Face, highlight_points, sizes};

#[test]
fn a_face_goes_through_a_name() {
    for face in [
        Face::new("Segoe UI".into(), Some(700), true),
        Face::new("Consolas".into(), None, false),
    ] {
        assert_eq!(Face::from_name(&face.name()), Some(face));
    }
    assert_eq!(Face::from_name("Segoe UI"), None);
}

#[test]
fn a_weight_that_cannot_be_is_the_regular_one() {
    for weight in [None, Some(0), Some(-1), Some(1000)] {
        assert_eq!(Face::new("Arial".into(), weight, false).weight, 400);
    }
}

#[test]
fn a_rounded_size_may_be_a_whole_one_nearby() {
    // 17 pixels is 12.75 points, and comes as 13. 18 is just as far.
    let points = highlight_points(13.0);
    let found = sizes(points, Scale::ONE, false);
    assert_eq!(found, [points, 17.0, 18.0]);
    // At 150% the text is one and a half times as large on the screen.
    assert_eq!(
        sizes(points, Scale::new(1.5), false),
        [points * 1.5, 25.5, 27.0]
    );
    // 14 and 15 pixels are both 11 points.
    assert_eq!(
        sizes(highlight_points(11.0), Scale::ONE, false)[1..],
        [14.0, 15.0]
    );
}

#[test]
fn a_whole_size_is_not_tried_twice() {
    assert_eq!(sizes(highlight_points(12.0), Scale::ONE, false), [16.0]);
}

#[test]
fn gdi_only_has_whole_pixels() {
    // Consolas of 15 pixels, which Notepad says is 11 points.
    assert!(sizes(highlight_points(11.0), Scale::ONE, true).contains(&15.0));
    let at_150 = sizes(highlight_points(11.0), Scale::new(1.5), true);
    assert_eq!(at_150, [21.0, 22.0, 23.0]);
    assert!(sizes(0.1, Scale::ONE, true).is_empty());
}
