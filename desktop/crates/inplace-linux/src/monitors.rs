//! The monitors, in the Shell's own coordinates.

use audie_inplace::gnome::{Display, LayoutMode};
use audie_inplace::space::{Rect, Scale, Stage};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Monitor {
    pub(crate) frame: Rect<Stage>,
    pub(crate) scale: f64,
}

/// A monitor as Mutter describes it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Described {
    pub(crate) at: (i32, i32),
    /// The size of its mode, in pixels, before it is turned.
    pub(crate) pixels: (i32, i32),
    pub(crate) scale: f64,
    /// `transform` of the Wayland protocol: the odd ones are turned by a quarter.
    pub(crate) transform: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Monitors {
    layout: LayoutMode,
    all: Vec<Monitor>,
}

impl Monitors {
    /// `None` when there is no monitor.
    pub(crate) fn new(layout: LayoutMode, described: &[Described]) -> Option<Self> {
        let all = described.iter().map(|d| {
            let (w, h) = match d.transform % 2 {
                0 => d.pixels,
                _ => (d.pixels.1, d.pixels.0),
            };
            let unit = match layout {
                LayoutMode::Logical => d.scale,
                LayoutMode::Physical => 1.0,
            };
            Monitor {
                frame: Rect::new(
                    f64::from(d.at.0),
                    f64::from(d.at.1),
                    (f64::from(w) / unit).round(),
                    (f64::from(h) / unit).round(),
                ),
                scale: d.scale,
            }
        });
        let all: Vec<Monitor> = all.collect();
        (!all.is_empty()).then_some(Self { layout, all })
    }

    pub(crate) fn frames(&self) -> Vec<Rect<Stage>> {
        self.all.iter().map(|m| m.frame).collect()
    }

    /// The display a window is on, the one that shows most of it, with XWayland's root `x11_width`
    /// wide.
    pub(crate) fn display_of(&self, window: &Rect<Stage>, x11_width: f64) -> Option<Display> {
        let shown = |m: &Monitor| m.frame.intersection(window).map_or(0.0, |r| r.w * r.h);
        let monitor = self
            .all
            .iter()
            .max_by(|a, b| shown(a).total_cmp(&shown(b)))?;
        let width = self.all.iter().map(|m| m.frame.max_x()).fold(0.0, f64::max);
        (width > 0.0 && x11_width > 0.0).then(|| Display {
            layout: self.layout,
            scale: monitor.scale,
            x11_ratio: x11_width / width,
        })
    }
}

/// How many units of the stage make a point on `display`.
pub(crate) fn points(display: &Display) -> Scale {
    match display.layout {
        LayoutMode::Logical => Scale::ONE,
        LayoutMode::Physical => Scale::new(display.scale),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn described(at: (i32, i32), pixels: (i32, i32), scale: f64, transform: u32) -> Described {
        Described {
            at,
            pixels,
            scale,
            transform,
        }
    }

    #[test]
    fn logical_monitors_take_their_size_over_the_scale() {
        let monitors = Monitors::new(
            LayoutMode::Logical,
            &[
                described((0, 0), (3840, 2160), 2.0, 0),
                described((1920, 0), (1600, 1000), 1.25, 1),
            ],
        )
        .unwrap();
        assert_eq!(
            monitors.frames(),
            [
                Rect::new(0.0, 0.0, 1920.0, 1080.0),
                Rect::new(1920.0, 0.0, 800.0, 1280.0),
            ]
        );
    }

    #[test]
    fn physical_monitors_keep_their_pixels() {
        let monitors = Monitors::new(
            LayoutMode::Physical,
            &[described((0, 0), (1600, 1000), 2.0, 0)],
        )
        .unwrap();
        assert_eq!(monitors.frames(), [Rect::new(0.0, 0.0, 1600.0, 1000.0)]);
        let display = monitors.display_of(&monitors.frames()[0], 1600.0).unwrap();
        assert_eq!(display.x11_ratio, 1.0);
        assert_eq!(points(&display), Scale::new(2.0));
    }

    #[test]
    fn a_window_across_two_monitors_is_on_the_one_that_shows_most_of_it() {
        let monitors = Monitors::new(
            LayoutMode::Logical,
            &[
                described((0, 0), (1600, 1000), 1.0, 0),
                described((1600, 0), (2560, 1600), 2.0, 0),
            ],
        )
        .unwrap();
        let on = |x: f64| {
            let window = Rect::new(x, 100.0, 400.0, 300.0);
            monitors.display_of(&window, 5760.0).unwrap()
        };
        assert_eq!(on(1300.0).scale, 1.0);
        assert_eq!(on(1500.0).scale, 2.0);
        // The root of XWayland spans both.
        assert_eq!(on(1500.0).x11_ratio, 2.0);
        assert_eq!(points(&on(1500.0)), Scale::ONE);
    }

    #[test]
    fn with_no_monitor_or_no_server_there_is_no_display() {
        assert_eq!(Monitors::new(LayoutMode::Logical, &[]), None);
        let one = Monitors::new(
            LayoutMode::Logical,
            &[described((0, 0), (800, 600), 1.0, 0)],
        )
        .unwrap();
        assert_eq!(one.display_of(&one.frames()[0], 0.0), None);
    }
}
