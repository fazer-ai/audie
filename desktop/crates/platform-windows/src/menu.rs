//! The menu of the window, which Windows opens for a key.

/// `SC_KEYMENU`: a key asks for the menu of the window.
const KEY_MENU: usize = 0xF100;
/// Windows keeps the last four bits for itself.
const COMMAND: usize = 0xFFF0;
/// `MF_SYSMENU`, in the high word of the message about a menu that closed.
const OF_THE_WINDOW: isize = 0x2000;

/// Alt or F10 pressed alone, which carries no letter. Alt+Space carries the space.
///
/// A window with no menu bar shows nothing for it, but its thread waits for a choice, and `WebView2`
/// waits for the thread.
pub(crate) fn is_for_a_key_alone(command: usize, letter: isize) -> bool {
    command & COMMAND == KEY_MENU && letter == 0
}

/// The menu of the window closed. After Esc, Windows goes back to a menu bar, which this window does not
/// have, and waits there the same way.
pub(crate) fn is_of_the_window(closed: isize) -> bool {
    (closed >> 16) & 0xFFFF == OF_THE_WINDOW
}
