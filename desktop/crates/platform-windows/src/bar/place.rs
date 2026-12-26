//! On which screen the bar goes, and where.

use std::cell::Cell;

use audie_overlay::Spot;

/// Between the bar and the edge, in points.
const GAP: f64 = 12.0;

/// Pixels to a point on a screen at 100%.
const BASE_DPI: f64 = 96.0;

/// A monitor. The area is in pixels and leaves out the task bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Screen {
    pub handle: isize,
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub dpi: u32,
}

impl Screen {
    pub(crate) fn scale(&self) -> f64 {
        f64::from(self.dpi) / BASE_DPI
    }

    /// The top left corner of a picture at `spot`.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a gap of a few dozen pixels"
    )]
    pub(crate) fn corner(&self, (width, height): (i32, i32), spot: Spot) -> (i32, i32) {
        let gap = (GAP * self.scale()).round() as i32;
        (
            self.left + spot.across.place(self.right - self.left, width, gap),
            self.top + spot.down.place(self.bottom - self.top, height, gap),
        )
    }
}

pub(crate) trait Screens {
    /// The one the pointer is on.
    fn pointed(&self) -> Option<Screen>;
    /// As it is now, or `None` if it was unplugged.
    fn again(&self, handle: isize) -> Option<Screen>;
}

/// The screen of the bar. Hidden, it follows the pointer each time the scale is asked for. The
/// picture is then drawn at that scale, so it goes on that screen and stays there while it is up.
#[derive(Default)]
pub(crate) struct Place {
    chosen: Cell<Option<isize>>,
    up: Cell<bool>,
}

impl Place {
    pub(crate) fn to_draw_for(&self, screens: &impl Screens) -> Option<Screen> {
        if !self.up.get() {
            self.chosen.set(None);
        }
        self.chosen(screens)
    }

    pub(crate) fn show(&self, screens: &impl Screens) -> Option<Screen> {
        self.up.set(true);
        self.chosen(screens)
    }

    pub(crate) fn hide(&self) {
        self.up.set(false);
        self.chosen.set(None);
    }

    fn chosen(&self, screens: &impl Screens) -> Option<Screen> {
        let still = self.chosen.get().and_then(|handle| screens.again(handle));
        let screen = still.or_else(|| screens.pointed())?;
        self.chosen.set(Some(screen.handle));
        Some(screen)
    }
}
