//! The guide of the permissions of macOS: a small window beside the settings that says the next step,
//! follows the person from screen to screen and leaves when the permission is given.
//!
//! What it decides builds and is tested on every system. The window is only on macOS.

mod page;
#[cfg_attr(
    not(target_os = "macos"),
    allow(
        dead_code,
        reason = "only the window uses it, and its tests run everywhere"
    )
)]
mod place;
#[cfg(target_os = "macos")]
mod sys;
mod trail;

pub use page::{Guide, Kind, Line, Page, Tone};
pub use trail::Sheet;

#[cfg(target_os = "macos")]
pub use sys::{Request, start};
