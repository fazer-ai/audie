//! The copy that came from the Microsoft Store.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use audie_platform::{Access, PlatformError};

use crate::permissions;
use crate::startup::Startup;
use crate::sys::package;
use crate::{private, sys};

fn family() -> Option<&'static str> {
    static FAMILY: OnceLock<Option<String>> = OnceLock::new();
    FAMILY.get_or_init(package::family).as_deref()
}

/// Whether this is that copy.
#[must_use]
pub fn is_here() -> bool {
    family().is_some()
}

/// Shows the question about the microphone, and calls `answered` when the person does.
pub fn ask_microphone(answered: impl FnOnce(Access) + Send + 'static) {
    permissions::ask(answered);
}

/// Whether the app opens with Windows.
pub fn startup() -> Result<Startup, PlatformError> {
    package::startup().map_err(|error| sys::failed("the startup task", &error))
}

/// Answers how it is after that: Windows does not let the app undo what the person did there.
pub fn set_startup(on: bool) -> Result<Startup, PlatformError> {
    package::set_startup(on).map_err(|error| sys::failed("changing the startup task", &error))
}

/// `folder` as the other programs find it.
#[must_use]
pub fn as_seen_outside(folder: &Path) -> PathBuf {
    match (family(), std::env::var_os("LOCALAPPDATA")) {
        (Some(family), Some(local)) => private::as_seen_outside(folder, Path::new(&local), family),
        _ => folder.to_owned(),
    }
}
