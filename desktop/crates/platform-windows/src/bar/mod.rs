//! The window of the bar: where it goes and what the pointer does on it. The window itself is in
//! `sys::bar`.

pub(crate) mod image;
pub(crate) mod place;
pub(crate) mod pointer;
#[cfg(target_os = "windows")]
mod window;

#[cfg(target_os = "windows")]
pub use window::WindowsBar;
