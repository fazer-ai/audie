#![allow(
    unsafe_code,
    reason = "whether Rosetta runs the process is only in sysctl"
)]

use audie_platform::{Permission, PlatformError};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSString, NSURL};

/// Opens the pane of `permission`. From macOS 27.3 on, the one for accessibility is "System & App
/// Protection Override".
pub(crate) fn open(permission: Permission) -> Result<(), PlatformError> {
    let pane = match permission {
        Permission::Accessibility => "Privacy_Accessibility",
        Permission::Microphone => "Privacy_Microphone",
        Permission::Screen => "Privacy_ScreenCapture",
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

/// Rosetta is running this process: it was built for Intel, and the Mac has an Apple chip.
pub(crate) fn is_translated() -> bool {
    let mut value: libc::c_int = 0;
    let mut size = size_of_val(&value);
    // SAFETY: the name ends in a zero, and the system writes at most `size` bytes to `value`.
    let status = unsafe {
        libc::sysctlbyname(
            c"sysctl.proc_translated".as_ptr(),
            (&raw mut value).cast(),
            &raw mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    // A Mac with an Intel processor does not know the name.
    status == 0 && value == 1
}
