//! The menu that Windows opens for a key.

/// Alt or F10 pressed alone, which carries no letter. Alt+Space carries the space.
///
/// A window with no menu bar shows nothing for it, but its thread waits for a choice, and `WebView2`
/// waits for the thread.
pub(crate) fn is_for_a_key_alone(_command: usize, _letter: isize) -> bool {
    false
}
