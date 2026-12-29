//! The menu that Windows opens for a key.

/// `SC_KEYMENU`: a key asks for the menu of the window.
const KEY_MENU: usize = 0xF100;
/// Windows keeps the last four bits for itself.
const COMMAND: usize = 0xFFF0;

/// Alt or F10 pressed alone, which carries no letter. Alt+Space carries the space.
///
/// A window with no menu bar shows nothing for it, but its thread waits for a choice, and `WebView2`
/// waits for the thread.
pub(crate) fn is_for_a_key_alone(command: usize, letter: isize) -> bool {
    command & COMMAND == KEY_MENU && letter == 0
}
