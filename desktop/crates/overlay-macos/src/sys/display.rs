//! The screens, by the functions of Core Graphics that answer on any thread.
#![allow(unsafe_code, reason = "a list comes back through a pointer")]

use objc2_core_graphics::{
    CGDirectDisplayID, CGDisplayCopyDisplayMode, CGDisplayIsActive, CGDisplayMode, CGError,
    CGEvent, CGGetDisplaysWithPoint, CGMainDisplayID,
};

use crate::screen::{Display, Screens};

pub(crate) struct Displays;

impl Screens for Displays {
    fn with_pointer(&self) -> Display {
        let id = under_pointer().unwrap_or_else(|| CGMainDisplayID());
        Display {
            id,
            scale: scale(id),
        }
    }

    fn still_there(&self, id: u32) -> Option<Display> {
        CGDisplayIsActive(id).then(|| Display {
            id,
            scale: scale(id),
        })
    }
}

fn under_pointer() -> Option<CGDirectDisplayID> {
    let event = CGEvent::new(None)?;
    let point = CGEvent::location(Some(&event));
    let (mut id, mut count) = (0, 0);
    // SAFETY: both pointers are to values that live through the call, and there is room for the one
    // screen it is told to give.
    let answer = unsafe { CGGetDisplaysWithPoint(point, 1, &raw mut id, &raw mut count) };
    (answer == CGError::Success && count > 0).then_some(id)
}

fn scale(id: CGDirectDisplayID) -> f64 {
    let mode = CGDisplayCopyDisplayMode(id);
    let points = CGDisplayMode::width(mode.as_deref());
    let pixels = CGDisplayMode::pixel_width(mode.as_deref());
    if points == 0 || pixels == 0 {
        return 1.0;
    }
    pixels as f64 / points as f64
}
