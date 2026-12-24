//! Asking macOS for the Accessibility permission.

use tauri::AppHandle;

#[cfg(target_os = "macos")]
const SETTINGS_PANE: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";

/// Asks for the permission in this order: drop the recorded decision, prompt
/// (which puts the app back in the list), open the list in System Settings.
///
/// macOS ties a grant to the signature the app had when it was given. After a
/// signature change (0.1.x was signed ad hoc) the switch still shows as on, the
/// app is not trusted, and the prompt may not come back. An untrusted app has
/// nothing to lose in that record, so it is dropped. A trusted one keeps it.
#[cfg(any(target_os = "macos", test))]
fn request_steps(
    trusted: bool,
    reset: impl FnOnce(),
    prompt: impl FnOnce(),
    open_settings: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    if trusted {
        return Ok(());
    }
    reset();
    prompt();
    open_settings()
}

#[cfg(target_os = "macos")]
fn reset_recorded_decision(identifier: &str) {
    match std::process::Command::new("/usr/bin/tccutil")
        .args(["reset", "Accessibility", identifier])
        .output()
    {
        Ok(out) if out.status.success() => {
            log::info!("Cleared the recorded Accessibility decision for {identifier}")
        }
        Ok(out) => log::warn!(
            "tccutil could not clear the Accessibility decision ({}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ),
        Err(e) => log::warn!("Failed to run tccutil: {e}"),
    }
}

#[cfg(target_os = "macos")]
fn open_settings_pane() -> Result<(), String> {
    let status = std::process::Command::new("/usr/bin/open")
        .arg(SETTINGS_PANE)
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("open exited with {status}"))
    }
}

/// Requests the Accessibility permission and opens its list in System Settings.
/// Does nothing when the app already has it.
#[tauri::command]
#[specta::specta]
pub async fn request_accessibility_access(app: AppHandle) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        use macos_accessibility_client::accessibility::{
            application_is_trusted, application_is_trusted_with_prompt,
        };
        request_steps(
            application_is_trusted(),
            || reset_recorded_decision(&app.config().identifier),
            || {
                application_is_trusted_with_prompt();
            },
            open_settings_pane,
        )
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app;
        Ok(())
    }
}

/// Opens System Settings > Privacy & Security > Accessibility.
#[tauri::command]
#[specta::specta]
pub async fn open_accessibility_settings() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        open_settings_pane()
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err("the Accessibility permission exists only on macOS".into())
    }
}

#[cfg(test)]
mod tests {
    use super::request_steps;
    use std::cell::RefCell;

    fn steps(trusted: bool) -> Vec<&'static str> {
        let log = RefCell::new(Vec::new());
        request_steps(
            trusted,
            || log.borrow_mut().push("reset"),
            || log.borrow_mut().push("prompt"),
            || {
                log.borrow_mut().push("settings");
                Ok(())
            },
        )
        .unwrap();
        log.into_inner()
    }

    #[test]
    fn a_granted_permission_is_never_reset() {
        assert!(steps(true).is_empty());
    }

    #[test]
    fn the_old_decision_goes_before_the_prompt_and_settings_open_last() {
        assert_eq!(steps(false), ["reset", "prompt", "settings"]);
    }
}
