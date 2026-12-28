//! The version for Intel also opens on a Mac with an Apple chip, where dictation cannot work. The
//! window says so before anything else, and leads to the right version.

use std::sync::atomic::{AtomicBool, Ordering};

use audie_contract::AppError;
use tauri::{AppHandle, Manager as _};
use tauri_plugin_opener::OpenerExt as _;

use crate::language::{own_language, site_page};
use crate::state::AppState;
use crate::system;

/// Until the app closes. Here and not in the window, which is another one each time it opens.
static GOES_ON: AtomicBool = AtomicBool::new(false);

pub(crate) fn is_to_warn() -> bool {
    system::is_intel_on_apple() && !GOES_ON.load(Ordering::Relaxed)
}

pub(crate) fn go_on() {
    GOES_ON.store(true, Ordering::Relaxed);
}

/// Opens the page with the right version and ends the app: the system does not replace an open one.
pub(crate) fn change(app: &AppHandle) -> Result<(), AppError> {
    let settings = app.state::<AppState>().settings().current().settings;
    // It shows the version of the computer that opens it.
    let page = site_page(&own_language(&settings), "/audie/download");
    app.opener().open_url(page, None::<&str>).map_err(|error| {
        tracing::error!(%error, "the download page did not open");
        AppError::new("system_failed")
    })?;
    app.exit(0);
    Ok(())
}
