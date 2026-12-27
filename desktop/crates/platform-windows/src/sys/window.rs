#![allow(unsafe_code, reason = "calls to the windows of other apps")]

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetWindowThreadProcessId,
};

use crate::host::Window;

pub(super) fn front() -> Option<Window> {
    // SAFETY: it takes nothing. There may be no window, and then the handle is null.
    let window = unsafe { GetForegroundWindow() };
    (!window.is_invalid()).then(|| describe(window))?
}

/// `None` when it has just closed.
fn describe(window: HWND) -> Option<Window> {
    let mut process = 0;
    // SAFETY: a handle that is no window any more is an error, and `process` outlives the call.
    let thread = unsafe { GetWindowThreadProcessId(window, Some(&raw mut process)) };
    if thread == 0 {
        return None;
    }
    // The longest name Windows takes, and the zero.
    let mut class = [0; 257];
    // SAFETY: the same for the handle, and the length goes with the buffer.
    let length = unsafe { GetClassNameW(window, &mut class) };
    let length = usize::try_from(length).unwrap_or_default();
    Some(Window {
        handle: window.0 as isize,
        process,
        class: String::from_utf16_lossy(&class[..length]),
    })
}
