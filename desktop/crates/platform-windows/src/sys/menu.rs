//! What a window of the app does not take from Windows.
#![allow(unsafe_code, reason = "calls about a window")]

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{EndMenu, WM_SYSCOMMAND, WM_UNINITMENUPOPUP};
use windows::core::Result;

use crate::menu;

/// Any number that is the same in every call.
const ID: usize = 1;

/// Only on the thread of the window.
pub(crate) fn wait_for_no_hidden_menu(window: isize) -> Result<()> {
    // SAFETY: a handle that is no window is an error, and the procedure lives as long as the program.
    unsafe { SetWindowSubclass(HWND(window as *mut _), Some(answer), ID, 0) }.ok()
}

extern "system" fn answer(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if message == WM_SYSCOMMAND && menu::is_for_a_key_alone(wparam.0, lparam.0) {
        return LRESULT(0);
    }
    // SAFETY: the message goes on as it came.
    let answered = unsafe { DefSubclassProc(window, message, wparam, lparam) };
    if message == WM_UNINITMENUPOPUP && menu::is_of_the_window(lparam.0) {
        // SAFETY: it takes nothing, and a thread with no menu open gets an error.
        if let Err(error) = unsafe { EndMenu() } {
            tracing::debug!(%error, "the menu of the window had already ended");
        }
    }
    answered
}
