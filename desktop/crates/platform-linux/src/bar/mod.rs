//! The window of the bar: where it goes and the form its picture takes. The window itself is in
//! `sys::bar`.

#[cfg(target_os = "linux")]
mod access;
pub(crate) mod image;
mod orders;
pub(crate) mod place;
#[cfg(target_os = "linux")]
mod window;

#[cfg(target_os = "linux")]
pub use window::LinuxBar;
