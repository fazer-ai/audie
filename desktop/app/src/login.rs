//! Opening with the system, when the person wants it.

use tauri::plugin::TauriPlugin;
use tauri::{AppHandle, Manager as _, Wry};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt as _};

use crate::state::AppState;

pub(crate) fn plugin() -> TauriPlugin<Wry> {
    tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec!["--hidden"]))
}

/// A development build never does it: its path is gone after the next clean.
pub(crate) fn apply(app: &AppHandle) {
    if cfg!(debug_assertions) {
        return;
    }
    let wanted = app
        .state::<AppState>()
        .settings()
        .current()
        .settings
        .launch_at_login;
    let login = app.autolaunch();
    let result = match (wanted, login.is_enabled()) {
        // Written again every time, in case the app was moved.
        (true, _) => login.enable(),
        (false, Ok(false)) => Ok(()),
        (false, _) => login.disable(),
    };
    if let Err(error) = result {
        tracing::error!(%error, wanted, "could not change opening at login");
    }
}
