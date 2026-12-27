use crate::host::Window;
use crate::stacking::{Stack, Step, steps};

const ABOVE: Window = Window(5);

const NORMAL: Stack = Stack {
    in_place: false,
    above: Some(ABOVE),
    source_topmost: false,
    panel_topmost: false,
};

#[test]
fn the_panel_goes_after_the_window_over_the_text() {
    assert_eq!(steps(NORMAL), [Step::After(ABOVE)]);
    let topmost = Stack {
        source_topmost: true,
        ..NORMAL
    };
    assert_eq!(steps(topmost), [Step::After(ABOVE)]);
}

#[test]
fn a_panel_in_place_is_left_alone() {
    let stack = Stack {
        in_place: true,
        ..NORMAL
    };
    assert_eq!(steps(stack), []);
}

#[test]
fn it_leaves_the_windows_on_top_with_the_text_that_had_it_there() {
    let stack = Stack {
        panel_topmost: true,
        ..NORMAL
    };
    assert_eq!(steps(stack), [Step::LeaveTopmost, Step::After(ABOVE)]);
    let both = Stack {
        source_topmost: true,
        ..stack
    };
    assert_eq!(steps(both), [Step::After(ABOVE)]);
}

#[test]
fn with_nothing_over_the_text_it_goes_on_top() {
    let stack = Stack {
        above: None,
        ..NORMAL
    };
    assert_eq!(steps(stack), [Step::Topmost]);
}
