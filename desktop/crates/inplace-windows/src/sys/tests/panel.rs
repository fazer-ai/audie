#![allow(unsafe_code, reason = "windows are looked at by handle")]

use std::sync::Arc;

use audie_inplace::color::Rgba;
use audie_inplace::layout::{Layout, Shape};
use audie_inplace::space::{Physical, Rect, Scale};
use audie_inplace::{Panel, PanelFrame, WindowRef};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    GW_HWNDNEXT, GWL_EXSTYLE, GetForegroundWindow, GetWindow, GetWindowLongPtrW, IsWindow,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT,
};

use super::super::LayeredPanel;
use super::super::windows::{PhysicalPixels, state, visible};
use super::hidden::{Hidden, until};
use crate::host::{Source, Window};

fn open() -> LayeredPanel {
    LayeredPanel::open(Arc::default()).unwrap()
}

fn frame(source: &Source, x: f64, width: f64) -> PanelFrame<Physical> {
    PanelFrame {
        layout: Layout {
            frame: Rect::new(x, 150.0, width, 24.0),
            shapes: vec![Shape {
                frame: Rect::new(1.0, 1.0, width - 2.0, 22.0),
                color: Rgba::hex(0xffd60a).at(0.0),
                radius: 3.0,
                outline: None,
                text: None,
            }],
        },
        window: WindowRef::new(source.clone()),
        scale: Scale::ONE,
    }
}

fn below(window: Window) -> Option<Window> {
    // SAFETY: a window that is gone, or the last one, is an error.
    unsafe { GetWindow(window.handle(), GW_HWNDNEXT) }
        .ok()
        .map(Window::from)
}

/// Raises a window above another one, as a user who clicks on it would, with no focus.
fn put_after(window: Window, after: Option<HWND>) {
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    // SAFETY: the window is one of this test.
    unsafe { SetWindowPos(window.handle(), after, 0, 0, 0, 0, flags) }.unwrap();
}

#[test]
fn the_panel_shows_at_the_frame_right_above_its_window() {
    let _pixels = PhysicalPixels::enter();
    let app = Hidden::open("EDIT", "um");
    let source = Source::new(app.window, false);
    // SAFETY: it takes nothing.
    let in_front = unsafe { GetForegroundWindow() };
    let mut panel = open();
    let window = panel.window();
    assert!(!visible(window.handle()));

    panel.show(&frame(&source, 200.5, 80.0));
    until("the panel shows", || visible(window.handle()));
    assert_eq!(
        state(window).frame,
        Some(Rect::new(200.0, 150.0, 81.0, 24.0))
    );
    until("it is right above the source", || {
        below(window) == Some(app.window)
    });
    assert!(!source.refused());

    panel.show(&frame(&source, 300.0, 40.0));
    until("it moves", || {
        state(window).frame == Some(Rect::new(300.0, 150.0, 40.0, 24.0))
    });

    // SAFETY: the window is alive.
    let style = unsafe { GetWindowLongPtrW(window.handle(), GWL_EXSTYLE) };
    // Clicks go through, the focus stays, and it is not in Alt+Tab.
    for flag in [WS_EX_TRANSPARENT, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW] {
        assert_ne!(style & flag.0 as isize, 0, "{flag:?}");
    }
    // SAFETY: it takes nothing.
    assert_eq!(in_front, unsafe { GetForegroundWindow() });

    panel.hide();
    until("it hides", || !visible(window.handle()));
    drop(panel);
    // SAFETY: it only says whether the handle is of a window.
    assert!(!unsafe { IsWindow(Some(window.handle())) }.as_bool());
}

#[test]
fn a_window_that_covers_the_text_covers_the_panel() {
    let app = Hidden::open("EDIT", "um");
    let cover = Hidden::open("EDIT", "dois");
    let source = Source::new(app.window, false);
    let mut panel = open();
    let window = panel.window();
    panel.show(&frame(&source, 200.0, 80.0));
    until("the panel shows", || below(window) == Some(app.window));

    // The app is raised over the panel, then another window over it.
    put_after(window, Some(app.window.handle()));
    put_after(cover.window, None);
    put_after(app.window, Some(cover.window.handle()));
    assert_eq!(below(cover.window), Some(app.window));
    panel.keep_above(&WindowRef::new(source));
    until("the panel is back between the two", || {
        below(cover.window) == Some(window) && below(window) == Some(app.window)
    });
}

#[test]
fn a_window_that_closed_does_not_keep_the_panel() {
    let app = Hidden::open("EDIT", "um");
    let source = Source::new(app.window, false);
    let mut panel = open();
    let window = panel.window();
    panel.show(&frame(&source, 200.0, 80.0));
    until("the panel shows", || visible(window.handle()));
    drop(app);
    panel.hide();
    until("it hides", || !visible(window.handle()));
}
