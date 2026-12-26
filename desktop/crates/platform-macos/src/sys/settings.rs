use audie_platform::{Permission, PlatformError};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSString, NSURL};

/// Opens the pane of `permission`. From macOS 27.3 on, the one for accessibility is "System & App
/// Protection Override".
pub(crate) fn open(permission: Permission) -> Result<(), PlatformError> {
    let pane = match permission {
        Permission::Accessibility => "Privacy_Accessibility",
        Permission::Microphone => "Privacy_Microphone",
    };
    let address = format!("x-apple.systempreferences:com.apple.preference.security?{pane}");
    let opened = NSURL::URLWithString(&NSString::from_str(&address))
        .is_some_and(|url| NSWorkspace::sharedWorkspace().openURL(&url));
    if opened {
        Ok(())
    } else {
        Err(PlatformError::Failed {
            detail: "the settings did not open".to_owned(),
        })
    }
}

/// The person asked the system for less movement.
pub(crate) fn reduced_motion() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}
