use audie_platform::{Access, Permission, Permissions, PlatformError};

use crate::access::{self, Step};
use crate::host::Trust as _;
use crate::screen::MacScreenReader;
use crate::sys::{Mac, microphone, screen, settings, trust};

/// The answers of macOS. They change while the app runs, so nothing is remembered.
///
/// Accessibility is never `NotAsked`: macOS does not tell it from a refusal.
#[derive(Debug, Clone, Copy, Default)]
pub struct MacPermissions;

impl MacPermissions {
    /// Accessibility is given for some apps or for all of them, over several screens of the settings
    /// (macOS 27.3 and later). Before that it is one switch.
    #[must_use]
    pub fn is_by_app(self) -> bool {
        Mac.trusted_for_all().is_some()
    }
}

impl Permissions for MacPermissions {
    fn accessibility(&self) -> Access {
        access::level(&Mac)
    }

    fn microphone(&self) -> Access {
        microphone::access()
    }

    /// macOS does not tell "never asked" from "refused".
    fn screen(&self) -> Access {
        if screen::is_allowed() {
            Access::Full
        } else {
            Access::Denied
        }
    }

    /// From macOS 27.3 on there is no question for accessibility, so this opens the settings.
    fn request(&self, permission: Permission) {
        match permission {
            Permission::Microphone => microphone::ask(),
            // The question comes only once. After that, this just keeps the app in the list.
            Permission::Screen => {
                screen::ask();
                MacScreenReader::warm_up();
                if let Err(error) = settings::open(permission) {
                    tracing::warn!(%error, "the settings did not open");
                }
            }
            Permission::Accessibility => {
                for step in access::steps_to_ask(&Mac) {
                    match step {
                        Step::ForgetAnswer => trust::forget_answer(),
                        Step::Ask => trust::ask(),
                        Step::OpenSettings => {
                            if let Err(error) = settings::open(permission) {
                                tracing::warn!(%error, "the settings did not open");
                            }
                        }
                    }
                }
            }
        }
    }

    fn open_settings(&self, permission: Permission) -> Result<(), PlatformError> {
        settings::open(permission)
    }
}
