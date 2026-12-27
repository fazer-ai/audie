//! The running apps, and what this one may do in them.
#![allow(unsafe_code, reason = "the check for the permission is a plain C call")]

use audie_inplace::chromium::{Family, family_of};
use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSRunningApplication, NSWorkspace};
use objc2_application_services::AXIsProcessTrusted;

use super::{Mac, ax};
use crate::host::Apps;

const ELECTRON: &str = "Contents/Frameworks/Electron Framework.framework";

/// Whether this app may read and control others, at least some of them.
pub(crate) fn trusted() -> bool {
    // SAFETY: it takes nothing and reads the state of this process.
    unsafe { AXIsProcessTrusted() }
}

impl Apps for Mac {
    fn front(&self) -> Option<i32> {
        // The threads this runs on have no pool of their own.
        autoreleasepool(|_| {
            let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
            Some(app.processIdentifier())
        })
    }

    fn family(&self, process: i32) -> Option<Family> {
        autoreleasepool(|_| {
            let app = NSRunningApplication::runningApplicationWithProcessIdentifier(process)?;
            let electron = app
                .bundleURL()
                .and_then(|url| url.to_file_path())
                .is_some_and(|bundle| bundle.join(ELECTRON).exists());
            let id = app.bundleIdentifier().map(|id| id.to_string());
            family_of(id.as_deref(), electron)
        })
    }

    fn turn_off(&self, process: i32, family: Family) -> bool {
        ax::turn_off(process, family)
    }
}
