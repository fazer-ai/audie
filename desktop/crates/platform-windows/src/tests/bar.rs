use std::cell::{Cell, RefCell};

use audie_overlay::{Picture, PointerEvent, Side, Spot};

use crate::bar::image::Image;
use crate::bar::place::{Place, Screen, Screens};
use crate::bar::pointer::{Input, Pointer};

/// 1920x1080 at 100%, with the task bar at the bottom.
const LEFT: Screen = Screen {
    handle: 1,
    left: -1920,
    top: 0,
    right: 0,
    bottom: 1040,
    dpi: 96,
};

/// 3840x2160 at 200%, with the task bar at the left.
const MAIN: Screen = Screen {
    handle: 2,
    left: 120,
    top: 0,
    right: 3840,
    bottom: 2160,
    dpi: 192,
};

struct Desk {
    plugged: RefCell<Vec<Screen>>,
    pointer_on: Cell<Screen>,
}

impl Desk {
    fn new() -> Self {
        Self {
            plugged: RefCell::new(vec![LEFT, MAIN]),
            pointer_on: Cell::new(MAIN),
        }
    }
}

impl Screens for Desk {
    fn pointed(&self) -> Option<Screen> {
        Some(self.pointer_on.get())
    }

    fn again(&self, handle: isize) -> Option<Screen> {
        let plugged = self.plugged.borrow();
        plugged.iter().find(|s| s.handle == handle).copied()
    }
}

#[test]
fn it_is_centered_on_the_edge_outside_of_the_task_bar() {
    assert_eq!(LEFT.corner((200, 40), Spot::BOTTOM), (-1060, 988));
    assert_eq!(LEFT.corner((200, 40), Spot::TOP), (-1060, 12));
    assert_eq!(MAIN.corner((400, 80), Spot::BOTTOM), (1780, 2056));
    assert_eq!(MAIN.corner((400, 80), Spot::TOP), (1780, 24));
}

#[test]
fn a_corner_is_as_far_from_both_edges() {
    let corner = Spot::new(Side::End, Side::End);
    assert_eq!(
        LEFT.corner((200, 40), corner),
        (LEFT.right - 212, LEFT.bottom - 52)
    );
    let left = Spot::new(Side::Start, Side::Middle);
    assert_eq!(LEFT.corner((200, 40), left).0, LEFT.left + 12);
}

#[test]
fn it_goes_on_the_screen_the_picture_was_drawn_for() {
    let (desk, place) = (Desk::new(), Place::default());
    assert_eq!(place.to_draw_for(&desk).unwrap().scale(), 2.0);
    desk.pointer_on.set(LEFT);
    assert_eq!(place.show(&desk), Some(MAIN));
}

#[test]
fn it_stays_there_while_it_is_up_and_follows_the_pointer_when_it_comes_back() {
    let (desk, place) = (Desk::new(), Place::default());
    place.show(&desk);
    desk.pointer_on.set(LEFT);
    assert_eq!(place.to_draw_for(&desk), Some(MAIN));
    assert_eq!(place.show(&desk), Some(MAIN));

    place.hide();
    assert_eq!(place.show(&desk), Some(LEFT));
}

#[test]
fn hidden_it_follows_the_pointer_each_time_it_is_asked() {
    let (desk, place) = (Desk::new(), Place::default());
    assert_eq!(place.to_draw_for(&desk), Some(MAIN));
    desk.pointer_on.set(LEFT);
    assert_eq!(place.to_draw_for(&desk), Some(LEFT));
}

#[test]
fn a_screen_that_was_unplugged_or_changed_scale_is_noticed() {
    let (desk, place) = (Desk::new(), Place::default());
    place.show(&desk);
    let larger = Screen { dpi: 240, ..MAIN };
    *desk.plugged.borrow_mut() = vec![LEFT, larger];
    assert_eq!(place.to_draw_for(&desk), Some(larger));

    *desk.plugged.borrow_mut() = vec![LEFT];
    desk.pointer_on.set(LEFT);
    assert_eq!(place.show(&desk), Some(LEFT));
}

#[test]
fn colors_go_in_the_order_of_windows() {
    let image = Image::new(&Picture {
        width: 2,
        height: 1,
        pixels: vec![1, 2, 3, 4, 0, 0, 0, 0],
    })
    .unwrap();
    assert_eq!((image.width, image.height), (2, 1));
    assert_eq!(image.pixels, [0x0401_0203, 0]);
}

#[test]
fn a_picture_whose_size_is_wrong_is_refused() {
    for (width, height, bytes) in [(2, 1, 4), (2, 1, 9), (0, 5, 0), (u32::MAX, 1, 4)] {
        let picture = Picture {
            width,
            height,
            pixels: vec![0; bytes],
        };
        assert!(Image::new(&picture).is_none(), "{width}x{height}");
    }
}

fn events(inputs: &[Input]) -> Vec<PointerEvent> {
    let mut pointer = Pointer::default();
    inputs.iter().filter_map(|i| pointer.on(*i)).collect()
}

#[test]
fn a_click_is_a_press_and_a_release_even_out_of_the_bar() {
    let inputs = [
        Input::Moved(1.0, 2.0),
        Input::Down(1.0, 2.0),
        Input::Up(-5.0, 2.0),
        // The bar letting go of the pointer.
        Input::Taken,
        Input::Moved(3.0, 2.0),
        Input::Left,
        Input::Left,
    ];
    assert_eq!(
        events(&inputs),
        [
            PointerEvent::Moved { x: 1.0, y: 2.0 },
            PointerEvent::Pressed { x: 1.0, y: 2.0 },
            PointerEvent::Released { x: -5.0, y: 2.0 },
            PointerEvent::Moved { x: 3.0, y: 2.0 },
            PointerEvent::Left,
        ]
    );
}

#[test]
fn a_press_that_was_taken_away_is_not_a_click() {
    let inputs = [Input::Down(1.0, 1.0), Input::Taken, Input::Up(1.0, 1.0)];
    assert_eq!(
        events(&inputs),
        [PointerEvent::Pressed { x: 1.0, y: 1.0 }, PointerEvent::Left]
    );
}

#[test]
fn a_button_that_went_down_elsewhere_is_not_a_click() {
    assert_eq!(events(&[Input::Up(1.0, 1.0)]), []);
}
