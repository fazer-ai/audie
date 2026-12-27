//! What the coordinates an app answers through AT-SPI mean, on GNOME.
//!
//! No app on Wayland knows where its window is, so each toolkit answers from
//! somewhere else and in units of its own. Taken for one another, the marker
//! lands hundreds of pixels away. [`Reading::of`] is the table that says which
//! question to ask an app and how to read the answer:
//!
//! | App | Ask for | From | In |
//! | --- | --- | --- | --- |
//! | Browser on Wayland | screen | the window's corner, shadow included | pixels of the app |
//! | GTK on Wayland | window | the window's corner, inside the shadow | logical units |
//! | LibreOffice on Wayland | window | the window's corner, shadow included | logical units |
//! | Any X11 app | screen | the corner of the screen | pixels of XWayland |
//!
//! Everything turns into the Shell's own coordinates ([`Stage`]), where the
//! windows are, and only the marker is converted once more, to XWayland's
//! ([`Display::to_x11`]).
//!
//! `measured.json` holds what Ubuntu 24.04 and 26.04 answered, with the place of
//! the word read off a screenshot, and the tests run the table over it. Not in
//! it, and so worked out only: the place of a word at 200% on 24.04 in a Wayland
//! app, and of one in an X11 app where XWayland is scaled (26.04). LibreOffice
//! on 24.04 answers without its toolbars, 62 too high, and has no reading that
//! works.

#[cfg(test)]
mod tests;

use crate::space::{AtSpi, Rect, Stage, X11Root};

/// The widest shadow a window has around it, both sides together, in logical
/// units. GTK 4 on Ubuntu 24.04 has 122.
const MAX_SHADOW: f64 = 128.0;

/// What draws the app's text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toolkit {
    /// Chromium, Electron and Firefox.
    Browser,
    /// GTK 3 and 4. A range answers with its first character on GTK 4: ask for
    /// the first and the last one, and join them.
    Gtk,
    LibreOffice,
}

/// How the app's window reaches the Shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Windowing {
    Wayland,
    X11,
}

/// What the Shell's coordinates are: `layout-mode` in the answer of
/// `org.gnome.Mutter.DisplayConfig.GetCurrentState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutMode {
    /// 1: logical units, whatever the scale.
    Logical,
    /// 2: pixels (24.04 with no fractional scaling).
    Physical,
}

impl LayoutMode {
    /// `None` for a value GNOME did not have when this was written.
    pub fn from_dbus(value: u32) -> Option<Self> {
        match value {
            1 => Some(Self::Logical),
            2 => Some(Self::Physical),
            _ => None,
        }
    }
}

/// The two questions AT-SPI takes (`CoordType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoordType {
    Screen,
    Window,
}

/// The display the window is on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Display {
    pub layout: LayoutMode,
    /// The scale of its monitor, as Mutter gives it.
    pub scale: f64,
    /// Width of XWayland's root window over the width of the Shell's stage. 1 on
    /// 24.04, 2 on 26.04 at any scale other than 100%.
    pub x11_ratio: f64,
}

/// What the app's answers count from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Origin {
    Screen,
    /// The corner of the window as the Shell has it, with the shadow.
    Window,
    /// The corner of what shows of the window.
    InsideShadow,
}

/// What the app's answers are in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    Logical,
    /// Logical units times the scale the app was told, on Wayland.
    AppPixel,
    X11Pixel,
}

/// How to read the answers of an app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    ask: CoordType,
    origin: Origin,
    unit: Unit,
    /// Of the window's size, which not every app gives in the unit of its
    /// coordinates.
    size_unit: Unit,
}

impl Reading {
    pub const fn of(toolkit: Toolkit, windowing: Windowing) -> Self {
        let (ask, origin, unit, size_unit) = match (toolkit, windowing) {
            (_, Windowing::X11) => (
                CoordType::Screen,
                Origin::Screen,
                Unit::X11Pixel,
                Unit::X11Pixel,
            ),
            (Toolkit::Browser, Windowing::Wayland) => (
                CoordType::Screen,
                Origin::Window,
                Unit::AppPixel,
                Unit::Logical,
            ),
            (Toolkit::Gtk, Windowing::Wayland) => (
                CoordType::Window,
                Origin::InsideShadow,
                Unit::Logical,
                Unit::Logical,
            ),
            (Toolkit::LibreOffice, Windowing::Wayland) => (
                CoordType::Window,
                Origin::Window,
                Unit::Logical,
                Unit::Logical,
            ),
        };
        Self {
            ask,
            origin,
            unit,
            size_unit,
        }
    }

    /// Which question to ask the app about its words.
    pub fn ask(&self) -> CoordType {
        self.ask
    }

    /// Whether a window of the Shell can be the app's, by its size. `app` is the
    /// width and height the app gives for its own window: some count the shadow
    /// and some do not.
    pub fn is_window(&self, app: (f64, f64), window: &Rect<Stage>, display: &Display) -> bool {
        let (dx, dy) = self.shadow(app, window, display);
        let widest = MAX_SHADOW * display.unit(Unit::Logical);
        let inside = |d: f64| d > 0.0 && d <= widest;
        (dx.abs() < 1.0 && dy.abs() < 1.0) || (inside(dx) && inside(dy))
    }

    /// Where a word is on the stage: `answer` is what the app said to
    /// [`ask`](Self::ask), `window` its window with the shadow, and `app` as in
    /// [`is_window`](Self::is_window).
    ///
    /// An answer with no size is not a place: browsers give one first, while
    /// they are still warming up. It stays empty here.
    pub fn to_stage(
        &self,
        answer: Rect<AtSpi>,
        app: (f64, f64),
        window: &Rect<Stage>,
        display: &Display,
    ) -> Rect<Stage> {
        let (x, y) = match self.origin {
            Origin::Screen => (0.0, 0.0),
            Origin::Window => (window.x, window.y),
            Origin::InsideShadow => {
                let (dx, dy) = self.shadow(app, window, display);
                (window.x + dx.max(0.0) / 2.0, window.y + dy.max(0.0) / 2.0)
            }
        };
        let unit = display.unit(self.unit);
        Rect::new(
            x + answer.x * unit,
            y + answer.y * unit,
            answer.w * unit,
            answer.h * unit,
        )
    }

    /// How much wider and taller the window is than the app says.
    fn shadow(&self, app: (f64, f64), window: &Rect<Stage>, display: &Display) -> (f64, f64) {
        let unit = display.unit(self.size_unit);
        (window.w - app.0 * unit, window.h - app.1 * unit)
    }
}

impl Display {
    /// Where to draw something of the stage in XWayland.
    pub fn to_x11(&self, rect: Rect<Stage>) -> Rect<X11Root> {
        let ratio = self.x11_ratio;
        Rect::new(
            rect.x * ratio,
            rect.y * ratio,
            rect.w * ratio,
            rect.h * ratio,
        )
    }

    /// How much of the stage one unit takes.
    fn unit(&self, unit: Unit) -> f64 {
        let logical = match self.layout {
            LayoutMode::Logical => 1.0,
            LayoutMode::Physical => self.app_scale(),
        };
        match unit {
            Unit::Logical => logical,
            Unit::AppPixel => logical / self.app_scale(),
            Unit::X11Pixel => 1.0 / self.x11_ratio,
        }
    }

    /// The scale an app is told, which Wayland counts in 120ths: Mutter's 1.5038
    /// is 1.5 to an app.
    fn app_scale(&self) -> f64 {
        (self.scale * 120.0).round() / 120.0
    }
}

/// Whether a window may be opened on this XWayland, by the release the X server says: 12401010 is
/// 24.1.10. Opening one can end that version, and the whole desktop with it, when nothing X11 ran
/// before. The correction is in 24.1.11 (bugs.launchpad.net/bugs/2166607). Nobody says which 24.1
/// brought it, so the ones before are refused too. Xorg never got past 21.
#[must_use]
pub fn xwayland_takes_windows(release: u32) -> bool {
    let version = (release / 100_000 % 100, release / 1_000 % 100);
    version != (24, 1) || release % 1_000 > 10
}
