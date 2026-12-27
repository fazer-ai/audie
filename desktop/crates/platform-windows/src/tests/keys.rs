use std::time::Duration;

use super::fake::{FakeWindows, window};
use crate::clipboard::Clipboard;
use crate::formats;
use crate::host::Stroke;
use crate::keys::{
    LEFT_ALT, LEFT_CONTROL, LEFT_SHIFT, LEFT_WIN, RIGHT_CONTROL, Shortcut, press, wait_for_release,
};
use audie_user_text::UserText;

/// "+" for a key going down and "-" for one going up.
fn posted(windows: &FakeWindows) -> String {
    let strokes = windows.posted.borrow();
    let show = |stroke: &Stroke| {
        let sign = if stroke.down { '+' } else { '-' };
        format!("{sign}{:x}", stroke.key)
    };
    strokes.iter().map(show).collect::<Vec<_>>().join(" ")
}

#[test]
fn each_shortcut_is_its_modifier_and_its_key() {
    for (shortcut, expected) in [
        (Shortcut::Copy, "+11 +43 -43 -11"),
        (Shortcut::CopyNearTerminal, "+11 +2d -2d -11"),
        (Shortcut::Paste, "+11 +56 -56 -11"),
        (Shortcut::PasteInTerminal, "+10 +2d -2d -10"),
        (Shortcut::Enter, "+d -d"),
        (Shortcut::ControlEnter, "+11 +d -d -11"),
    ] {
        let windows = FakeWindows::new();
        press(&windows, shortcut).unwrap();
        assert_eq!(posted(&windows), expected);
    }
}

#[test]
fn what_is_still_held_goes_up_after_a_key_that_does_nothing() {
    let windows = FakeWindows::new();
    *windows.held.borrow_mut() = vec![LEFT_SHIFT, LEFT_ALT, LEFT_WIN];
    press(&windows, Shortcut::Copy).unwrap();
    assert_eq!(
        posted(&windows),
        "+e8 -e8 -a0 -a4 -5b +11 +43 -43 -11",
        "the menu or the Start screen would open"
    );
}

#[test]
fn the_modifier_of_the_shortcut_itself_does_not_go_up_before() {
    let windows = FakeWindows::new();
    *windows.held.borrow_mut() = vec![LEFT_CONTROL, RIGHT_CONTROL];
    press(&windows, Shortcut::Copy).unwrap();
    assert_eq!(posted(&windows), "+11 +43 -43 -11");

    let windows = FakeWindows::new();
    *windows.held.borrow_mut() = vec![LEFT_CONTROL, LEFT_SHIFT];
    press(&windows, Shortcut::PasteInTerminal).unwrap();
    assert_eq!(posted(&windows), "+e8 -e8 -a2 +10 +2d -2d -10");
}

#[test]
fn keys_wait_for_the_shortcut_to_be_released_but_not_for_ever() {
    let windows = FakeWindows::new();
    windows.held.borrow_mut().push(LEFT_ALT);
    windows.after(250, |windows| windows.held.borrow_mut().clear());
    wait_for_release(&windows);
    assert_eq!(windows.elapsed(), Duration::from_millis(250));

    windows.held.borrow_mut().push(LEFT_ALT);
    wait_for_release(&windows);
    assert_eq!(windows.elapsed(), Duration::from_millis(1250));
}

#[test]
fn copying_and_pasting_wait_for_the_release() {
    let paste = |clipboard: &Clipboard, windows: &FakeWindows| {
        let target = windows.front.borrow().clone().unwrap();
        clipboard.paste_into(windows, &target, &UserText::new("oi"))
    };
    let copy = |clipboard: &Clipboard, windows: &FakeWindows| {
        let target = windows.front.borrow().clone().unwrap();
        clipboard.copy_from(windows, &target).map(drop)
    };
    let ways: [&dyn Fn(&Clipboard, &FakeWindows) -> _; 2] = [&paste, &copy];
    for way in ways {
        let windows = FakeWindows::new();
        windows.held.borrow_mut().push(LEFT_ALT);
        windows.after(250, |windows| windows.held.borrow_mut().clear());
        way(&Clipboard::default(), &windows).unwrap();
        assert!(!posted(&windows).contains("a4"), "Alt was still down");
    }
}

#[test]
fn a_terminal_is_pasted_into_with_the_keys_all_of_them_know() {
    let windows = FakeWindows::new();
    windows.switch_to(window("mintty", 10));
    let target = windows.front.borrow().clone().unwrap();
    let text = UserText::new("ls");
    Clipboard::default()
        .paste_into(&windows, &target, &text)
        .unwrap();
    assert_eq!(posted(&windows), "+10 +2d -2d -10");
    assert!(windows.has(&formats::from_text(&text)));
}
