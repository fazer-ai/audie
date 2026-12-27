//! Where windows and screens are, from the window server.
#![allow(
    unsafe_code,
    reason = "the window server describes a window in an untyped dictionary"
)]

use audie_inplace::WindowState;
use audie_inplace::palette::Appearance;
use audie_inplace::space::{AxPoints, Rect};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFDictionary, CFPreferencesCopyAppValue, CFRetained, CFString, CFType,
    CGRect, kCFPreferencesAnyApplication,
};
use objc2_core_graphics::{
    CGDisplayBounds, CGError, CGGetActiveDisplayList, CGMainDisplayID,
    CGRectMakeWithDictionaryRepresentation, CGWindowListCopyWindowInfo, CGWindowListOption,
    kCGWindowBounds, kCGWindowIsOnscreen,
};

use super::Mac;
use crate::host::{WindowNumber, Windows};

type Description = CFDictionary<CFString, CFType>;

/// More screens than any Mac drives.
const MAX_SCREENS: u32 = 16;

impl Windows for Mac {
    fn window_state(&self, window: WindowNumber) -> WindowState<AxPoints> {
        let window = describe(window);
        WindowState {
            frame: window.as_deref().and_then(frame),
            // A window that was closed is not in the list at all.
            onscreen: window.as_deref().is_some_and(is_onscreen),
            // The panel sits right above the window, so what covers one covers the other.
            occluders: Vec::new(),
        }
    }

    fn screens(&self) -> Vec<Rect<AxPoints>> {
        let mut ids = [0; MAX_SCREENS as usize];
        let mut count = 0;
        // SAFETY: the array has as many places as are named, and both pointers are to live locals.
        let error =
            unsafe { CGGetActiveDisplayList(MAX_SCREENS, ids.as_mut_ptr(), &raw mut count) };
        if error != CGError::Success {
            return Vec::new();
        }
        ids.iter()
            .take(count as usize)
            .map(|&id| rect(CGDisplayBounds(id)))
            .collect()
    }
}

fn rect(rect: CGRect) -> Rect<AxPoints> {
    Rect::new(
        rect.origin.x,
        rect.origin.y,
        rect.size.width,
        rect.size.height,
    )
}

fn describe(window: WindowNumber) -> Option<CFRetained<Description>> {
    let list = CGWindowListCopyWindowInfo(CGWindowListOption::OptionIncludingWindow, window.0)?;
    // SAFETY: the list holds one dictionary per window, of strings to Core Foundation objects.
    let list = unsafe { CFRetained::cast_unchecked::<CFArray<Description>>(list) };
    list.get(0)
}

fn frame(window: &Description) -> Option<Rect<AxPoints>> {
    // SAFETY: a constant of the framework, set before any code of ours runs.
    let key = unsafe { kCGWindowBounds };
    let bounds = window.get(key)?.downcast::<CFDictionary>().ok()?;
    let mut out = CGRect::default();
    // SAFETY: the window server makes this dictionary for this call, and the pointer is to a live
    // local of the right type.
    let read = unsafe { CGRectMakeWithDictionaryRepresentation(Some(&bounds), &raw mut out) };
    read.then(|| rect(out))
}

/// The key is missing from a window that is minimized or in another space.
fn is_onscreen(window: &Description) -> bool {
    // SAFETY: a constant of the framework, set before any code of ours runs.
    let key = unsafe { kCGWindowIsOnscreen };
    window
        .get(key)
        .and_then(|value| value.downcast::<CFBoolean>().ok())
        .is_some_and(|value| value.as_bool())
}

/// The height of the main screen, where the windows of AppKit count from, upwards.
pub(super) fn main_height() -> f64 {
    CGDisplayBounds(CGMainDisplayID()).size.height
}

/// The appearance of the system. An app that chose its own is not known.
pub(crate) fn appearance() -> Appearance {
    // SAFETY: a constant of the framework, set before any code of ours runs.
    let everywhere = unsafe { kCFPreferencesAnyApplication };
    let style = CFPreferencesCopyAppValue(
        &CFString::from_static_str("AppleInterfaceStyle"),
        everywhere,
    );
    let style = style.and_then(|style| {
        let style: &CFType = &style;
        style.downcast_ref::<CFString>().map(ToString::to_string)
    });
    if style.is_some_and(|style| style.eq_ignore_ascii_case("dark")) {
        Appearance::Dark
    } else {
        Appearance::Light
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_that_is_not_there_is_not_on_screen() {
        let state = Mac.window_state(WindowNumber(u32::MAX - 1));
        assert_eq!(state.frame, None);
        assert!(!state.onscreen);
    }
}
