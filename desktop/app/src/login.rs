//! Opening with the system, when the person wants it.

use tauri::plugin::TauriPlugin;
use tauri::{AppHandle, Manager as _, Wry};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt as _};

use crate::state::AppState;
use crate::store;

pub(crate) fn plugin() -> TauriPlugin<Wry> {
    tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec!["--hidden"]))
}

pub(crate) fn start(app: &AppHandle) {
    if store::is_here() {
        store::login::start(app);
    } else {
        apply(app);
    }
}

/// After the settings were saved. `before` is what they said until then.
pub(crate) fn changed(app: &AppHandle, before: bool, now: bool) {
    if !store::is_here() {
        apply(app);
    } else if before != now {
        store::login::change(now);
    }
}

/// A development build never does it: its path is gone after the next clean.
fn apply(app: &AppHandle) {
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
