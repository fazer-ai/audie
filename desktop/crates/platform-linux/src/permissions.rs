use std::process::{Command, Stdio};
use std::sync::Arc;
use std::thread;

use audie_platform::{Access, Permission, Permissions, PlatformError};

use crate::sys::Portal;

/// The answers of Ubuntu.
///
/// Reading the selection needs no permission. Typing on Wayland does, and takes the place of the
/// accessibility of macOS. On X11 nothing asks. An app outside of a sandbox has the microphone.
#[derive(Clone)]
pub struct LinuxPermissions {
    /// `None` on X11.
    pub(crate) portal: Option<Arc<Portal>>,
}

impl Permissions for LinuxPermissions {
    fn accessibility(&self) -> Access {
        self.portal
            .as_ref()
            .map_or(Access::NotNeeded, |portal| portal.access())
    }

    fn microphone(&self) -> Access {
        Access::NotNeeded
    }

    /// The question of typing comes up again after a refusal too. It is answered in the background.
    fn request(&self, permission: Permission) {
        let (Permission::Accessibility, Some(portal)) = (permission, &self.portal) else {
            return;
        };
        let portal = Arc::clone(portal);
        let asked = thread::Builder::new()
            .name("audie-permission".to_owned())
            .spawn(move || {
                if let Err(error) = portal.ask() {
                    tracing::warn!(%error, "the permission could not be asked for");
                }
            });
        if let Err(error) = asked {
            tracing::warn!(%error, "the permission could not be asked for");
        }
    }

    /// GNOME has no screen for the permission of typing: it is given in the question.
    fn open_settings(&self, permission: Permission) -> Result<(), PlatformError> {
        match permission {
            Permission::Accessibility | Permission::Screen => Err(PlatformError::Unsupported),
            Permission::Microphone => open_sound_settings(),
        }
    }
}

fn open_sound_settings() -> Result<(), PlatformError> {
    let mut opened = Command::new("gnome-control-center")
        .arg("sound")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| PlatformError::Failed {
            detail: format!("the settings did not open: {error}"),
        })?;
    // Waited for, or it stays as a zombie once the person closes it.
    let waited = thread::Builder::new()
        .name("audie-settings".to_owned())
        .spawn(move || opened.wait().map(drop));
    if let Err(error) = waited {
        tracing::debug!(%error, "nobody waits for the settings to close");
    }
    Ok(())
}
