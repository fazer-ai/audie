//! Which app this process is: the installed release (`ai.fazer.reader`) or
//! the dev app (`ai.fazer.reader.dev`, from `tauri.dev.conf.json`, which
//! `bun run tauri dev` merges in). The identifier comes from the merged
//! config, so `tauri dev --release` is still the dev app and
//! `tauri build --debug` is still the release. Everything that must keep the
//! two apart (keychain service, default shortcuts, update checks, the dev
//! marker) asks here, never `cfg!(debug_assertions)`.

use std::sync::OnceLock;

/// The identifier of a release build. It keeps the app's first name
/// (fazer.ai reader, up to 0.3.1): the data folder, the keychain entries and
/// the macOS permissions hang on it, and a new one would lose them all.
pub const RELEASE_IDENTIFIER: &str = "ai.fazer.reader";

/// The identifier `tauri.dev.conf.json` gives the dev app.
pub const DEV_IDENTIFIER: &str = "ai.fazer.reader.dev";

static IDENTIFIER: OnceLock<String> = OnceLock::new();

/// Records the identifier of the merged config, before anything reads it.
pub fn init(identifier: &str) {
    let _ = IDENTIFIER.set(identifier.to_string());
}

/// The app identifier. Before [`init`] (tests, the release smoke test) it is
/// the release one.
pub fn identifier() -> &'static str {
    IDENTIFIER
        .get()
        .map(String::as_str)
        .unwrap_or(RELEASE_IDENTIFIER)
}

/// Whether this is the dev app.
pub fn is_dev() -> bool {
    identifier() == DEV_IDENTIFIER
}

/// The process name of the dev app on Linux. The release's Wayland
/// shortcut is `pkill -USR2 -n fazer-ai-audie`, which matches the process
/// name, and `tauri dev` runs the same binary name: without this, the
/// shortcut would reach the dev app whenever it started last.
#[cfg(target_os = "linux")]
pub const DEV_PROCESS_NAME: &std::ffi::CStr = c"audie-dev";

/// Renames the dev app's process on Linux (see [`DEV_PROCESS_NAME`]). Call
/// it on the main thread, whose name is the process name.
pub fn rename_dev_process() {
    #[cfg(target_os = "linux")]
    if is_dev() {
        // SAFETY: PR_SET_NAME reads a NUL-terminated string of at most 16
        // bytes, which DEV_PROCESS_NAME is.
        let result = unsafe {
            libc::prctl(
                libc::PR_SET_NAME,
                DEV_PROCESS_NAME.as_ptr() as libc::c_ulong,
                0 as libc::c_ulong,
                0 as libc::c_ulong,
                0 as libc::c_ulong,
            )
        };
        if result != 0 {
            // Before the logger starts, so stderr.
            eprintln!(
                "could not rename the dev process: {}",
                std::io::Error::last_os_error()
            );
        }
    }
}

/// The product name up to 0.3.1, which named the login item.
const FORMER_PRODUCT_NAME: &str = "fazer.ai reader";

/// Removes the login item a version up to 0.3.1 left under the former name.
/// The current name has its own, so the app would start twice, or an entry
/// would point at an executable that is gone.
fn remove_former_login_item() {
    let former = std::env::current_exe()
        .map_err(|e| e.to_string())
        .and_then(|exe| {
            let mut builder = auto_launch::AutoLaunchBuilder::new();
            builder
                .set_app_name(FORMER_PRODUCT_NAME)
                .set_app_path(&exe.to_string_lossy());
            #[cfg(target_os = "macos")]
            builder.set_macos_launch_mode(auto_launch::MacOSLaunchMode::LaunchAgent);
            builder.build().map_err(|e| e.to_string())
        });
    match former.and_then(|item| item.disable().map_err(|e| e.to_string())) {
        Ok(()) => {}
        Err(e) => log::warn!("could not remove the former login item: {e}"),
    }
}

/// Turns the login item on or off. The dev app never touches it: its
/// executable lives in the Cargo target folder, which a later release or
/// `--debug` build overwrites, so a dev login item could start a release
/// at the next login.
pub fn apply_autostart(app: &tauri::AppHandle, enabled: bool) {
    use tauri_plugin_autostart::ManagerExt;
    if is_dev() {
        log::info!("the dev app leaves the login item alone (autostart_enabled={enabled})");
        return;
    }
    remove_former_login_item();
    let manager = app.autolaunch();
    let _ = if enabled {
        manager.enable()
    } else {
        manager.disable()
    };
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_config_identifiers_are_these() {
        let release: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let dev: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.dev.conf.json")).unwrap();
        assert_eq!(release["identifier"], super::RELEASE_IDENTIFIER);
        assert_eq!(dev["identifier"], super::DEV_IDENTIFIER);
    }

    /// `pkill -n fazer-ai-audie` (the Wayland shortcut in README.md) must
    /// not match the dev app, and Linux keeps 15 bytes of a process name.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_dev_process_name_is_not_matched_by_the_release_shortcut() {
        let name = super::DEV_PROCESS_NAME.to_str().unwrap();
        assert!(name.len() <= 15, "{name}");
        assert!(!name.contains("fazer-ai-audie"), "{name}");
    }
}
