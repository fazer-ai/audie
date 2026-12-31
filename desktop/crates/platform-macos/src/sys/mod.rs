//! The calls to macOS, one kind per file. Nothing here decides anything.

mod ax;
mod keyboard;
mod layout;
pub(crate) mod microphone;
mod pasteboard;
pub(crate) mod picture;
pub(crate) mod screen;
pub(crate) mod settings;
pub(crate) mod trust;

use std::thread;
use std::time::{Duration, Instant};

use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSPasteboard, NSWorkspace};

use audie_user_text::UserText;

use crate::host::{App, Clock, Contents, Desktop, Pasteboard, Unreadable};

/// This Mac.
pub(crate) struct Mac;

impl Desktop for Mac {
    fn front_app(&self) -> Option<App> {
        // The threads this runs on have no pool of their own.
        autoreleasepool(|_| {
            let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
            Some(App {
                process: u32::try_from(app.processIdentifier()).ok()?,
                bundle: app.bundleIdentifier().map(|bundle| bundle.to_string()),
            })
        })
    }

    fn secure_input(&self) -> bool {
        keyboard::secure_input()
    }
}

impl Pasteboard for Mac {
    fn change_count(&self) -> isize {
        NSPasteboard::generalPasteboard().changeCount()
    }

    fn contents(&self) -> Result<Contents, Unreadable> {
        pasteboard::contents(&NSPasteboard::generalPasteboard())
    }

    fn text(&self) -> Option<UserText> {
        pasteboard::text(&NSPasteboard::generalPasteboard())
    }

    fn replace(&self, contents: &Contents) {
        pasteboard::replace(&NSPasteboard::generalPasteboard(), contents);
    }

    fn write_passing(&self, text: &UserText) {
        pasteboard::write_passing(&NSPasteboard::generalPasteboard(), text);
    }
}

impl Clock for Mac {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn sleep(&self, time: Duration) {
        thread::sleep(time);
    }
}
