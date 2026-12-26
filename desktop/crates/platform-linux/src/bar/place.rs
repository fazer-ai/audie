//! On which screen the bar goes, and where. Everything is in pixels of the X server.
//!
//! The bar goes on the main screen: on Wayland no app is told where the pointer or the window in
//! focus is.

use audie_overlay::Spot;

/// Between the bar and the edge, in points.
const GAP: f64 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Area {
    fn is_inside(&self, other: &Self) -> bool {
        self.x >= other.x
            && self.y >= other.y
            && self.x + self.width <= other.x + other.width
            && self.y + self.height <= other.y + other.height
    }
}

/// A screen the bar can go on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Screen {
    /// Without the bar of GNOME and the dock.
    pub usable: Area,
    /// Pixels to a point.
    pub scale: f64,
}

impl Screen {
    /// `usable` has an area for each monitor, in an order that is not said. `points` is the width of
    /// this monitor as apps count it, when GNOME says.
    pub(crate) fn new(monitor: Area, usable: &[Area], points: Option<f64>) -> Self {
        Self {
            usable: usable
                .iter()
                .find(|area| area.is_inside(&monitor))
                .copied()
                .unwrap_or(monitor),
            scale: points
                .filter(|points| *points > 0.0)
                .map_or(1.0, |points| f64::from(monitor.width) / points),
        }
    }

    /// The top left corner of a picture at `spot`.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a gap of a few dozen pixels"
    )]
    pub(crate) fn corner(&self, (width, height): (i32, i32), spot: Spot) -> (i32, i32) {
        let gap = (GAP * self.scale).round() as i32;
        let area = self.usable;
        (
            area.x + spot.across.place(area.width, width, gap),
            area.y + spot.down.place(area.height, height, gap),
        )
    }
}

#[cfg(test)]
mod tests {
    use audie_overlay::Side;

    use super::*;

    const MONITOR: Area = Area {
        x: 1920,
        y: 0,
        width: 2560,
        height: 1600,
    };

    #[test]
    fn the_bar_stays_out_of_the_dock_and_the_bar_of_gnome() {
        let left = Area {
            x: 0,
            y: 32,
            width: 1920,
            height: 1048,
        };
        let usable = Area {
            x: 2060,
            y: 64,
            width: 2420,
            height: 1536,
        };
        let screen = Screen::new(MONITOR, &[left, usable], Some(1280.0));
        assert_eq!(screen.scale, 2.0);
        assert_eq!(screen.corner((400, 80), Spot::TOP), (3070, 88));
        assert_eq!(screen.corner((400, 80), Spot::BOTTOM), (3070, 1496));
        let corner = Spot::new(Side::End, Side::Start);
        assert_eq!(screen.corner((400, 80), corner), (4056, 88));
    }

    #[test]
    fn with_nothing_known_the_whole_monitor_is_used_at_its_own_size() {
        for points in [None, Some(0.0)] {
            let screen = Screen::new(MONITOR, &[], points);
            assert_eq!(screen.usable, MONITOR);
            assert_eq!(screen.scale, 1.0);
        }
    }
}
