#![allow(unsafe_code, reason = "windows of another program, played by this one")]

use windows::Win32::Foundation::COLORREF;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, LAYERED_WINDOW_ATTRIBUTES_FLAGS, LWA_ALPHA, LWA_COLORKEY,
    SetLayeredWindowAttributes, WINDOW_EX_STYLE, WS_EX_LAYERED, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::w;

use super::super::screen::look;
use crate::host::Look;

/// The look of a window that is never shown. `with` is how much of its color it has.
fn look_of(style: WINDOW_EX_STYLE, with: Option<(u8, LAYERED_WINDOW_ATTRIBUTES_FLAGS)>) -> Look {
    // SAFETY: the class is a constant, and there is nothing to outlive the call.
    let window = unsafe {
        CreateWindowExW(
            style,
            w!("Static"),
            None,
            WS_POPUP,
            0,
            0,
            10,
            10,
            None,
            None,
            None,
            None,
        )
    }
    .unwrap();
    if let Some((alpha, flags)) = with {
        // SAFETY: the window is ours.
        unsafe { SetLayeredWindowAttributes(window, COLORREF(0), alpha, flags) }.unwrap();
    }
    let look = look(window.into());
    // SAFETY: the window is of this thread.
    unsafe { DestroyWindow(window) }.unwrap();
    look
}

#[test]
fn a_layered_window_hides_what_is_behind_it_by_how_much_of_its_color_it_has() {
    let layered = WS_EX_LAYERED;
    for (style, with, expected) in [
        (WINDOW_EX_STYLE(0), None, Look::Opaque),
        (layered, Some((255, LWA_ALPHA)), Look::Opaque),
        (layered, Some((230, LWA_ALPHA)), Look::Opaque),
        (layered, Some((38, LWA_ALPHA)), Look::Clear),
        (layered, Some((0, LWA_ALPHA)), Look::Clear),
        // A color of it may be all there is in it.
        (layered, Some((0, LWA_COLORKEY)), Look::Unknown),
        // It gives its own pixels.
        (layered, None, Look::Unknown),
        (
            layered | WS_EX_TRANSPARENT,
            Some((255, LWA_ALPHA)),
            Look::Clear,
        ),
        (WS_EX_TRANSPARENT, None, Look::Clear),
    ] {
        assert_eq!(look_of(style, with), expected, "{style:?} {with:?}");
    }
}
