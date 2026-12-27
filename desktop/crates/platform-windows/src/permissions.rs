use audie_platform::{Access, Permission, Permissions, PlatformError};

use crate::microphone;
use crate::sys::{privacy, settings};

/// The answers of Windows. They change while the app runs, so nothing is remembered.
///
/// Accessibility needs no permission. The microphone has a switch in the settings, and Windows never
/// asks about it for a desktop app.
#[derive(Debug, Clone, Copy, Default)]
pub struct WindowsPermissions;

impl Permissions for WindowsPermissions {
    fn accessibility(&self) -> Access {
        Access::NotNeeded
    }

    fn microphone(&self) -> Access {
        microphone::access(privacy::microphone())
    }

    /// There is no question to show, so this opens the settings when the switch is off.
    fn request(&self, permission: Permission) {
        if permission == Permission::Microphone
            && self.microphone() == Access::Denied
            && let Err(error) = settings::open_microphone()
        {
            tracing::warn!(%error, "the settings did not open");
        }
    }

    fn open_settings(&self, permission: Permission) -> Result<(), PlatformError> {
        match permission {
            Permission::Microphone => settings::open_microphone(),
            Permission::Accessibility => Err(PlatformError::Unsupported),
        }
    }
}
