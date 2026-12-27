//! What the privacy settings of Windows say about the microphone.

use audie_platform::Access;

/// The switches of the settings page. `None` for one that was never written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Switches {
    /// Of the machine, set by an administrator.
    pub device: Option<bool>,
    /// "Let desktop apps access your microphone".
    pub desktop_apps: Option<bool>,
    /// "Let apps access your microphone".
    pub apps: Option<bool>,
}

/// The switch for apps in general counts only when there is none for desktop apps: tools that turn
/// off tracking leave it off, and desktop apps still record.
///
/// Windows never asks about a desktop app, so this is never `NotAsked`.
pub(crate) fn access(switches: Switches) -> Access {
    let Switches {
        device,
        desktop_apps,
        apps,
    } = switches;
    if device == Some(false) || desktop_apps.or(apps) == Some(false) {
        Access::Denied
    } else if device.or(desktop_apps).or(apps).is_none() {
        // Before Windows 10 1903 there is nothing to switch.
        Access::NotNeeded
    } else {
        Access::Full
    }
}
