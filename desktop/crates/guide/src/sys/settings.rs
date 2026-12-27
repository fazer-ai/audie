//! The windows of the settings of macOS: place, size and layer, never what is in them.
#![allow(
    unsafe_code,
    reason = "the window server describes a window in an untyped dictionary"
)]

use objc2_app_kit::NSRunningApplication;
use objc2_core_foundation::{
    CFArray, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGRect,
};
use objc2_core_graphics::{
    CGDisplayBounds, CGMainDisplayID, CGRectMakeWithDictionaryRepresentation,
    CGWindowListCopyWindowInfo, CGWindowListOption, kCGWindowBounds, kCGWindowLayer,
    kCGWindowOwnerPID,
};
use objc2_foundation::NSString;

use crate::place::Area;
use crate::trail::Sheet;

const SETTINGS: &str = "com.apple.systempreferences";
/// Smaller than this it is a tooltip or a shadow.
const SMALLEST: (f64, f64) = (60.0, 30.0);
const NARROWEST_MAIN: f64 = 600.0;

type Description = CFDictionary<CFString, CFType>;

pub(super) struct Settings {
    pub main: Area,
    pub sheets: Vec<Sheet>,
}

/// None when they are not on screen.
pub(super) fn windows() -> Option<Settings> {
    let app = NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(
        SETTINGS,
    ))
    .firstObject()?;
    let process = i64::from(app.processIdentifier());
    let options =
        CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    let list = CGWindowListCopyWindowInfo(options, 0)?;
    // SAFETY: the list holds one dictionary per window, of strings to Core Foundation objects.
    let list = unsafe { CFRetained::cast_unchecked::<CFArray<Description>>(list) };
    let mut windows: Vec<(CGRect, i64)> = list
        .iter()
        .filter_map(|window| read(&window, process))
        .collect();
    // The widest: the sheet of the whole Mac is taller than the main window.
    let main = windows
        .iter()
        .enumerate()
        .filter(|(_, (frame, layer))| *layer == 0 && frame.size.width > NARROWEST_MAIN)
        .max_by(|(_, (a, _)), (_, (b, _))| a.size.width.total_cmp(&b.size.width))
        .map(|(index, _)| index)?;
    let (main, _) = windows.swap_remove(main);
    let sheets = windows
        .into_iter()
        .map(|(frame, layer)| Sheet {
            width: frame.size.width,
            height: frame.size.height,
            layer,
        })
        .collect();
    Some(Settings {
        main: upwards(main),
        sheets,
    })
}

fn read(window: &Description, process: i64) -> Option<(CGRect, i64)> {
    // SAFETY: a constant of the framework, set before any code of ours runs.
    let owner = unsafe { kCGWindowOwnerPID };
    if number(window, owner)? != process {
        return None;
    }
    // SAFETY: the same.
    let layer = number(window, unsafe { kCGWindowLayer })?;
    // SAFETY: the same.
    let bounds = window.get(unsafe { kCGWindowBounds })?;
    let bounds = bounds.downcast::<CFDictionary>().ok()?;
    let mut frame = CGRect::default();
    // SAFETY: the window server makes this dictionary for this call, and the pointer is to a live
    // local of the right type.
    let is_read = unsafe { CGRectMakeWithDictionaryRepresentation(Some(&bounds), &raw mut frame) };
    let is_window = frame.size.width > SMALLEST.0 && frame.size.height > SMALLEST.1;
    (is_read && is_window).then_some((frame, layer))
}

fn number(window: &Description, key: &CFString) -> Option<i64> {
    window.get(key)?.downcast::<CFNumber>().ok()?.as_i64()
}

/// The window server counts from the top of the main screen, and AppKit from its bottom.
fn upwards(frame: CGRect) -> Area {
    let height = CGDisplayBounds(CGMainDisplayID()).size.height;
    Area {
        x: frame.origin.x,
        y: height - frame.origin.y - frame.size.height,
        width: frame.size.width,
        height: frame.size.height,
    }
}
