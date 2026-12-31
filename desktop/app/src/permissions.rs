//! What the system lets the app do, as the window shows it.

use audie_contract::{Access, AppError, Permissions};
use audie_platform::{Permission, Permissions as _, PlatformError};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager as _};

use crate::shortcuts;
use crate::state::AppState;
use crate::system;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) enum PermissionKind {
    Accessibility,
    Microphone,
    Screen,
    Shortcuts,
    Support,
}

/// Looks again. The status only changes when an answer did.
pub(crate) fn refresh(app: &AppHandle) {
    let state = app.state::<AppState>();
    let system = state.system().permissions();
    state.core().set_permissions(Permissions {
        accessibility: access(system.accessibility()),
        microphone: access(system.microphone()),
        screen: access(system.screen()),
        shortcuts: shortcuts::access(app),
        support: system::support(),
    });
}

/// The system's own question the first time, and its screen after an answer.
pub(crate) fn ask(app: &AppHandle, kind: PermissionKind) -> Result<(), AppError> {
    let state = app.state::<AppState>();
    let system = state.system().permissions();
    let (permission, now) = match kind {
        PermissionKind::Accessibility => (Permission::Accessibility, system.accessibility()),
        PermissionKind::Microphone => (Permission::Microphone, system.microphone()),
        PermissionKind::Screen => (Permission::Screen, system.screen()),
        PermissionKind::Shortcuts => {
            shortcuts::allow(app);
            return Ok(());
        }
        PermissionKind::Support => {
            system::allow_support();
            refresh(app);
            return Ok(());
        }
    };
    // The first request is also what puts the app in the list of the system's screen.
    let is_first = now == audie_platform::Access::NotAsked
        || (permission != Permission::Microphone && now == audie_platform::Access::Denied);
    if is_first {
        system.request(permission);
        // The microphone is only a question the first time. The others go on in the settings.
        if permission != Permission::Microphone {
            system::guide(app, permission);
        }
        return Ok(());
    }
    system::guide(app, permission);
    system.open_settings(permission).map_err(|error| {
        if error != PlatformError::Unsupported {
            tracing::error!(%error, "the settings of the system did not open");
        }
        AppError::new(error.code())
    })
}

pub(crate) fn access(access: audie_platform::Access) -> Access {
    match access {
        audie_platform::Access::NotAsked => Access::NotAsked,
        audie_platform::Access::Denied => Access::Denied,
        audie_platform::Access::Limited => Access::Limited,
        audie_platform::Access::Full => Access::Full,
        audie_platform::Access::NotNeeded => Access::NotNeeded,
    }
}
