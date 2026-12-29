//! The copy that came from the Microsoft Store, which updates it. There is one only on Windows.

#[cfg(not(target_os = "windows"))]
use std::path::{Path, PathBuf};

#[cfg(target_os = "windows")]
pub(crate) use audie_platform_windows::store::{as_seen_outside, ask_microphone, is_here};

/// Opening with Windows is a task of the package there, which the person can also switch in the
/// settings of Windows.
#[cfg(target_os = "windows")]
pub(crate) mod login {
    use audie_platform_windows::store::{set_startup, startup};
    use audie_platform_windows::{AtStart, Startup, at_start, while_open};
    use tauri::{AppHandle, Manager as _};

    use audie_contract::Topic;

    use crate::commands::announce;
    use crate::state::AppState;

    /// When the app opens: what the person did in Windows since then counts.
    pub(crate) fn start(app: &AppHandle) {
        let state = app.state::<AppState>();
        let wanted = state.settings().current().settings.launch_at_login;
        let now = match startup() {
            Ok(now) => now,
            Err(error) => {
                tracing::error!(%error, "could not see if the app opens at login");
                return;
            }
        };
        match at_start(wanted, now) {
            AtStart::Nothing => {}
            AtStart::TurnOn => change(true),
            AtStart::KeepOn => {
                if let Err(error) = state.settings().update(|s| s.launch_at_login = true) {
                    tracing::error!(%error, "could not keep that the app opens at login");
                }
            }
        }
        tracing::info!(wanted, ?now, "opening at login");
    }

    pub(crate) fn change(on: bool) {
        match set_startup(on) {
            Ok(now) => tracing::info!(on, ?now, "opening at login changed"),
            Err(error) => tracing::error!(%error, on, "could not change opening at login"),
        }
    }

    /// Only the person can turn it on again, in the settings of Windows. What they changed there with
    /// the app open goes to its settings.
    pub(crate) fn is_off_in_windows(app: &AppHandle) -> bool {
        let Ok(now) = startup() else { return false };
        let settings = app.state::<AppState>();
        let settings = settings.settings();
        let wanted = settings.current().settings.launch_at_login;
        if let Some(on) = while_open(wanted, now) {
            match settings.update(|s| s.launch_at_login = on) {
                Ok(_) => announce(app, Topic::Settings),
                Err(error) => tracing::error!(%error, "could not keep if the app opens at login"),
            }
        }
        now == Startup::OffInWindows
    }
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn is_here() -> bool {
    false
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn ask_microphone(_: impl FnOnce(audie_platform::Access) + Send + 'static) {}

#[cfg(not(target_os = "windows"))]
pub(crate) fn as_seen_outside(folder: &Path) -> PathBuf {
    folder.to_owned()
}

#[cfg(not(target_os = "windows"))]
pub(crate) mod login {
    use tauri::AppHandle;

    pub(crate) fn start(_: &AppHandle) {}

    pub(crate) fn change(_: bool) {}

    pub(crate) fn is_off_in_windows(_: &AppHandle) -> bool {
        false
    }
}
