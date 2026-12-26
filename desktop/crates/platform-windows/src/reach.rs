//! Which windows take keys from this app.

use audie_platform::PlatformError;

use crate::host::{Desktop, Integrity, Window};

/// Windows drops the keys sent to a process above this one, such as an app opened as administrator,
/// and does not say so. UI Automation answers nothing there either. A level that is not known does
/// not stop anything: most of the time it is an app like any other.
pub(crate) fn check(host: &impl Desktop, window: &Window) -> Result<(), PlatformError> {
    let out_of_reach = match host.integrity(window.process) {
        Integrity::Level(theirs) => host.own_integrity().is_some_and(|ours| theirs > ours),
        Integrity::Refused => true,
        Integrity::Unknown => false,
    };
    if out_of_reach {
        Err(PlatformError::NotAllowed)
    } else {
        Ok(())
    }
}

/// In a terminal Ctrl+C with nothing selected stops the program that is running, and Ctrl+V may be
/// a key of the program.
pub(crate) fn is_terminal(window: &Window) -> bool {
    const CLASSES: [&str; 6] = [
        "ConsoleWindowClass",
        "CASCADIA_HOSTING_WINDOW_CLASS",
        "mintty",
        "PuTTY",
        "org.wezfurlong.wezterm",
        "Alacritty",
    ];
    CLASSES.contains(&window.class.as_str())
}
