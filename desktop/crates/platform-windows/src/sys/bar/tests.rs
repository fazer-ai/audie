//! The real window, on the desktop of the tests. What a click on it does needs a screen: `try bar`,
//! in the examples, shows it.
#![allow(unsafe_code, reason = "looking at the window from outside")]

use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GWL_STYLE, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, IsWindow,
    MA_NOACTIVATE, PostMessageW, SendMessageW, WINDOW_LONG_PTR_INDEX, WM_MOUSEACTIVATE,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_VISIBLE,
};

use super::super::station;
use super::*;
use crate::bar::place::Screens;

/// For what takes a moment, and does not come only when the test fails.
const PATIENCE: Duration = Duration::from_secs(5);

fn open() -> (Panel, Receiver<PointerEvent>) {
    let (send, events) = channel();
    let on_pointer = move |event| {
        // The test may have ended.
        let _unheard = send.send(event);
    };
    let panel = Panel::open(Arc::new(on_pointer)).unwrap();
    (panel, events)
}

/// The left half can be clicked and the right half is empty.
fn half(width: i32, height: i32) -> Image {
    let row = (0..width).map(|x| if x < width / 2 { 0xFF20_3040 } else { 0 });
    Image {
        width,
        height,
        pixels: row.cycle().take((width * height) as usize).collect(),
    }
}

fn shown(image: Image, corner: (i32, i32)) -> Order {
    Order::Show {
        image,
        controls: Vec::new(),
        corner,
    }
}

/// Waits until the window did everything it had been told.
fn catch_up(window: HWND, events: &Receiver<PointerEvent>) {
    let last = PointerEvent::Moved { x: 7.0, y: 7.0 };
    post(window, WM_MOUSEMOVE, (7, 7));
    while events.recv_timeout(PATIENCE).unwrap() != last {}
}

fn post(window: HWND, message: u32, (x, y): (i16, i16)) {
    let point = u32::from(x.cast_unsigned()) | u32::from(y.cast_unsigned()) << 16;
    // SAFETY: the message carries only a point.
    unsafe { PostMessageW(Some(window), message, WPARAM(0), LPARAM(point as isize)) }.unwrap();
}

fn rectangle(window: HWND) -> (i32, i32, i32, i32) {
    let _pixels = InPixels::on_this_thread();
    let mut area = RECT::default();
    // SAFETY: it outlives the call.
    unsafe { GetWindowRect(window, &raw mut area) }.unwrap();
    (area.left, area.top, area.right, area.bottom)
}

fn style(window: HWND, which: WINDOW_LONG_PTR_INDEX) -> u32 {
    // SAFETY: it takes a handle and gives a number.
    unsafe { GetWindowLongPtrW(window, which) as u32 }
}

/// `IsWindowVisible` is never true on a desktop that no screen shows.
fn is_visible(window: HWND) -> bool {
    style(window, GWL_STYLE) & WS_VISIBLE.0 != 0
}

#[test]
fn it_shows_the_last_picture_where_it_was_told_and_never_takes_the_focus() {
    let _turn = station::enter();
    // SAFETY: it takes nothing.
    let in_front = || unsafe { GetForegroundWindow() };
    let _other = station::Window::open("Edit", "", 0);
    let before = in_front();
    let (panel, events) = open();
    let window = panel.handle.window();
    assert!(!is_visible(window));

    for (size, corner) in [((40, 10), (20, 30)), ((60, 20), (12, 14))] {
        panel.order(shown(half(size.0, size.1), corner));
        catch_up(window, &events);
        assert!(is_visible(window));
        let (left, top) = corner;
        let whole = (left, top, left + size.0, top + size.1);
        assert_eq!(rectangle(window), whole);
    }
    assert_eq!(in_front(), before);
    // SAFETY: the window answers on its thread, and the message carries nothing that is read.
    let on_click = unsafe { SendMessageW(window, WM_MOUSEACTIVATE, None, None) };
    assert_eq!(on_click.0, MA_NOACTIVATE as isize);
    let expected = WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
    assert_eq!(style(window, GWL_EXSTYLE), expected.0);

    panel.order(Order::Hide);
    catch_up(window, &events);
    assert!(!is_visible(window));
}

#[test]
fn the_pointer_is_heard_and_leaves_when_the_bar_hides() {
    let _turn = station::enter();
    let (panel, events) = open();
    let window = panel.handle.window();
    panel.order(shown(half(40, 10), (20, 30)));
    post(window, WM_LBUTTONDOWN, (3, 4));
    post(window, WM_LBUTTONUP, (-3, 4));
    let next = || events.recv_timeout(PATIENCE).unwrap();
    assert_eq!(next(), PointerEvent::Pressed { x: 3.0, y: 4.0 });
    assert_eq!(next(), PointerEvent::Released { x: -3.0, y: 4.0 });
    panel.order(Order::Hide);
    assert_eq!(next(), PointerEvent::Left);
}

#[test]
fn it_closes_with_its_owner() {
    let _turn = station::enter();
    let (panel, events) = open();
    let window = panel.handle.window();
    drop(panel);
    // The thread ends and drops the function, with the window already closed.
    assert!(events.recv_timeout(PATIENCE).is_err());
    // SAFETY: it takes a handle and gives a yes or no.
    assert!(!unsafe { IsWindow(Some(window)) }.as_bool());
}

#[test]
fn two_can_be_open() {
    let _turn = station::enter();
    let (first, second) = (open(), open());
    assert_ne!(first.0.handle.window(), second.0.handle.window());
}

#[test]
fn the_screen_is_found_with_its_scale() {
    let _turn = station::enter();
    let screen = Monitors.pointed().unwrap();
    assert!(screen.right > screen.left && screen.bottom > screen.top);
    assert!(screen.dpi >= 96, "{screen:?}");
    assert_eq!(Monitors.again(screen.handle), Some(screen));
    assert_eq!(Monitors.again(1), None);
}
