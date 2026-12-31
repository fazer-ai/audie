use crate::area::{Area, Drawing};

fn area(left: i32, top: i32, width: i32, height: i32) -> Area {
    Area {
        left,
        top,
        width,
        height,
    }
}

#[test]
fn it_is_the_same_area_drawn_from_any_corner() {
    for (from, to) in [
        ((10, 20), (110, 60)),
        ((110, 60), (10, 20)),
        ((110, 20), (10, 60)),
    ] {
        let mut drawing = Drawing::on((800, 600));
        drawing.down(from);
        drawing.moved((50, 50));
        assert_eq!(drawing.up(to), Some(area(10, 20, 100, 40)));
    }
}

#[test]
fn it_ends_at_the_edge_of_the_screen() {
    let mut drawing = Drawing::on((800, 600));
    drawing.down((700, 500));
    drawing.moved((-30, 900));
    assert_eq!(drawing.area(), Some(area(0, 500, 700, 100)));
    assert_eq!(drawing.up((900, 900)), Some(area(700, 500, 100, 100)));
}

#[test]
fn a_click_chooses_nothing_and_the_person_draws_again() {
    let mut drawing = Drawing::on((800, 600));
    drawing.down((100, 100));
    assert_eq!(drawing.up((102, 300)), None);
    assert_eq!(drawing.area(), None);
    drawing.down((100, 100));
    assert_eq!(drawing.up((200, 110)), Some(area(100, 100, 100, 10)));
}

#[test]
fn nothing_is_drawn_without_the_button() {
    let mut drawing = Drawing::on((800, 600));
    drawing.moved((100, 100));
    assert_eq!(drawing.up((200, 200)), None);
    drawing.down((100, 100));
    drawing.lost();
    drawing.moved((200, 200));
    assert_eq!(drawing.area(), None);
}
