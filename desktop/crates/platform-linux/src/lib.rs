//! `audie-platform` for Ubuntu with GNOME: the selection, typing text, the permissions, the
//! shortcuts and the window of the bar.
//!
//! [`LinuxPlatform`] hands out the reader and the inserter, which share one clipboard. Everything
//! that decides is written against the traits in `host`, and the calls to the system are in `sys`.
//!
//! On Wayland no app sees the others, so each thing goes by the way GNOME leaves open:
//!
//! | What | How |
//! | --- | --- |
//! | The selection and the clipboard | XWayland, whose selections GNOME keeps equal to its own |
//! | What the field in focus is | AT-SPI |
//! | Pressing keys | the RemoteDesktop portal, which asks the person once ([`Consent`]) |
//! | A part of the screen | the Screenshot portal, which asks the person once, and a window of X11 to draw on ([`LinuxScreenReader`]) |
//! | The bar | a window of X11 ([`LinuxBar`]) |
//! | Shortcuts | the GlobalShortcuts portal, or custom shortcuts of GNOME ([`ShortcutRoute`]) |
//!
//! It has no async runtime to be started: the calls that need one run it on the calling thread.
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "elsewhere only the tests use what decides")
)]

mod bar;
mod clipboard;
mod consent;
mod focus;
mod formats;
mod host;
mod insertion;
mod keys;
#[cfg(target_os = "linux")]
mod permissions;
#[cfg(target_os = "linux")]
mod platform;
mod screen;
mod selection;
mod session;
mod shortcuts;
#[cfg(target_os = "linux")]
mod sys;
#[cfg(test)]
mod tests;

pub use consent::{Consent, ConsentStore};
pub use screen::{FindLines, Picture};
pub use session::{Session, ShortcutRoute};
pub use shortcuts::accelerator::{Accelerator, BadAccelerator};
pub use shortcuts::{Action, Bound, Shortcut, ShortcutError, ShortcutEvent};

#[cfg(target_os = "linux")]
pub use {
    bar::LinuxBar,
    permissions::LinuxPermissions,
    platform::{
        LinuxPlatform, LinuxScreenReader, LinuxSelectionReader, LinuxTextInserter,
        ask_about_screen_again, current_session, reads_screen, screen_refusal,
    },
    shortcuts::{CustomShortcuts, PortalShortcuts},
};

/// Whether the other apps say what is in them, which Ubuntu leaves off. Without it a page of a
/// browser is not marked, and a password field in it is not known for one.
#[cfg(target_os = "linux")]
#[must_use]
pub fn apps_describe_themselves() -> bool {
    sys::gsettings::apps_describe_themselves()
}

/// Turns it on for the whole desktop, so only when the person asks. Apps already open have to be
/// opened again.
///
/// # Errors
///
/// [`PlatformError::Failed`](audie_platform::PlatformError::Failed) when GNOME does not take it.
#[cfg(target_os = "linux")]
pub fn let_apps_describe_themselves() -> Result<(), audie_platform::PlatformError> {
    sys::gsettings::let_apps_describe_themselves()
        .map_err(|detail| audie_platform::PlatformError::Failed { detail })
}

/// The person asked the system for less movement.
#[cfg(target_os = "linux")]
#[must_use]
pub fn reduced_motion() -> bool {
    sys::gsettings::reduced_motion()
}
