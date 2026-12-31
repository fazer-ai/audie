use audie_platform::{Access, Permission, Permissions, PlatformError};

use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use crate::sys::{package, privacy, settings};
use crate::{microphone, store};

/// The answers of Windows. They change while the app runs, so nothing is remembered.
///
/// Accessibility needs no permission. The microphone has a switch in the settings, and Windows asks
/// about it only for the copy of the Microsoft Store.
#[derive(Debug, Clone, Copy, Default)]
pub struct WindowsPermissions;

impl Permissions for WindowsPermissions {
    fn accessibility(&self) -> Access {
        Access::NotNeeded
    }

    fn microphone(&self) -> Access {
        if !store::is_here() {
            return microphone::access(privacy::microphone());
        }
        package::microphone().unwrap_or_else(|error| {
            tracing::error!(%error, "could not see if the microphone is allowed");
            // Recording says it if it is not.
            Access::Full
        })
    }

    /// Shows the question where there is one, and opens the settings when the switch is off.
    fn request(&self, permission: Permission) {
        if permission != Permission::Microphone {
            return;
        }
        let access = self.microphone();
        if access == Access::NotAsked {
            ask(|_| {});
        } else if access == Access::Denied
            && let Err(error) = settings::open_microphone()
        {
            tracing::warn!(%error, "the settings did not open");
        }
    }

    fn open_settings(&self, permission: Permission) -> Result<(), PlatformError> {
        match permission {
            Permission::Microphone => settings::open_microphone(),
            Permission::Accessibility | Permission::Screen => Err(PlatformError::Unsupported),
        }
    }
}

/// On a thread of its own, since the person takes as long as they want to answer. With the question
/// already open it does nothing, and `answered` is not called.
pub(crate) fn ask(answered: impl FnOnce(Access) + Send + 'static) {
    static IS_ASKING: AtomicBool = AtomicBool::new(false);
    if IS_ASKING.swap(true, Ordering::AcqRel) {
        return;
    }
    let started = thread::Builder::new()
        .name("microphone-question".to_owned())
        .spawn(move || {
            let answer = package::ask_microphone();
            IS_ASKING.store(false, Ordering::Release);
            match answer {
                Ok(answer) => {
                    tracing::info!(?answer, "the microphone was asked for");
                    answered(answer);
                }
                Err(error) => tracing::error!(%error, "could not ask for the microphone"),
            }
        });
    if let Err(error) = started {
        IS_ASKING.store(false, Ordering::Release);
        tracing::error!(%error, "could not ask for the microphone");
    }
}
