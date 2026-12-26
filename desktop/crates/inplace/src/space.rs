//! Coordinates that say which space they are in.
//!
//! Every system places text in a space of its own, and passing a rectangle of
//! one as if it were of another draws the marker in the wrong place with no
//! error. A [`Rect`] carries its space in its type, so that does not compile.
//!
//! All of them have the origin at the top left and `y` growing down. AppKit's
//! windows are the exception: the macOS backend flips at its own edge.

use std::fmt;
use std::marker::PhantomData;

/// A coordinate space. The types that implement it are only names.
pub trait Space: Copy + PartialEq + Send + Sync + 'static {
    /// How the space is called in logs.
    const NAME: &'static str;
}

macro_rules! spaces {
    ($($(#[$doc:meta])* $name:ident),+ $(,)?) => {$(
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum $name {}

        impl Space for $name {
            const NAME: &'static str = stringify!($name);
        }
    )+};
}

spaces! {
    /// macOS: the points Accessibility answers in, from the top left of the
    /// main screen.
    AxPoints,
    /// Windows: pixels of the whole desktop.
    Physical,
    /// GNOME: the Shell's own coordinates. Pixels or logical units, by the
    /// layout mode (see [`crate::gnome`]).
    Stage,
    /// GNOME: pixels of the root window of XWayland, where the marker is drawn.
    X11Root,
    /// GNOME: what an app answered through AT-SPI, whose meaning depends on the
    /// app. Only [`crate::gnome`] knows how to read it.
    AtSpi,
    /// Inside the panel that draws the highlight, from its top left.
    InPanel,
}

/// A rectangle in the space `S`: its top left corner and its size.
#[derive(Clone, Copy, PartialEq)]
pub struct Rect<S: Space> {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    space: PhantomData<S>,
}

impl<S: Space> Rect<S> {
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self {
            x,
            y,
            w,
            h,
            space: PhantomData,
        }
    }

    pub fn max_x(&self) -> f64 {
        self.x + self.w
    }

    pub fn max_y(&self) -> f64 {
        self.y + self.h
    }

    pub fn is_empty(&self) -> bool {
        self.w <= 0.5 || self.h <= 0.5
    }

    pub fn intersects(&self, other: &Self) -> bool {
        self.x < other.max_x()
            && other.x < self.max_x()
            && self.y < other.max_y()
            && other.y < self.max_y()
    }

    pub fn intersection(&self, other: &Self) -> Option<Self> {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let max_x = self.max_x().min(other.max_x());
        let max_y = self.max_y().min(other.max_y());
        (max_x > x && max_y > y).then(|| Self::new(x, y, max_x - x, max_y - y))
    }

    /// The smallest rectangle that holds both.
    pub fn union(&self, other: &Self) -> Self {
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        Self::new(
            x,
            y,
            self.max_x().max(other.max_x()) - x,
            self.max_y().max(other.max_y()) - y,
        )
    }

    /// Grown by `dx` on the left and right and `dy` on the top and bottom.
    pub fn outset(&self, dx: f64, dy: f64) -> Self {
        Self::new(
            self.x - dx,
            self.y - dy,
            self.w + 2.0 * dx,
            self.h + 2.0 * dy,
        )
    }

    /// Whether two rectangles are the same within half a unit: apps round the
    /// same place differently from one answer to the next.
    pub fn same_place(&self, other: &Self) -> bool {
        (self.x - other.x).abs() <= 0.5
            && (self.y - other.y).abs() <= 0.5
            && (self.w - other.w).abs() <= 0.5
            && (self.h - other.h).abs() <= 0.5
    }

    /// The same rectangle inside a panel that covers `panel`.
    pub fn inside(&self, panel: &Self) -> Rect<InPanel> {
        Rect::new(self.x - panel.x, self.y - panel.y, self.w, self.h)
    }
}

impl<S: Space> fmt::Debug for Rect<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}({}, {}, {} x {})",
            S::NAME,
            self.x,
            self.y,
            self.w,
            self.h
        )
    }
}

/// How many units of a space make one point, for the sizes this crate fixes
/// (a padding, a border): 1 where the space is already in points, the
/// monitor's scale where it is in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scale(f64);

impl Scale {
    pub const ONE: Self = Self(1.0);

    /// Anything that is not a positive number counts as 1.
    pub fn new(units_per_point: f64) -> Self {
        if units_per_point.is_finite() && units_per_point > 0.0 {
            Self(units_per_point)
        } else {
            Self::ONE
        }
    }

    pub fn factor(self) -> f64 {
        self.0
    }

    /// `points` in units of the space.
    pub fn of(self, points: f64) -> f64 {
        points * self.0
    }
}

impl Default for Scale {
    fn default() -> Self {
        Self::ONE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rectangle_inside_a_panel_counts_from_its_top_left() {
        let panel: Rect<Stage> = Rect::new(147.0, 98.0, 46.0, 18.0);
        let word = Rect::new(150.0, 100.0, 40.0, 14.0);
        assert_eq!(word.inside(&panel), Rect::new(3.0, 2.0, 40.0, 14.0));
    }

    #[test]
    fn a_rectangle_prints_its_space() {
        let rect: Rect<Physical> = Rect::new(1.0, 2.5, 3.0, 4.0);
        assert_eq!(format!("{rect:?}"), "Physical(1, 2.5, 3 x 4)");
    }

    #[test]
    fn rectangles_that_only_touch_do_not_intersect() {
        let a: Rect<Stage> = Rect::new(0.0, 0.0, 10.0, 10.0);
        let b = Rect::new(10.0, 0.0, 10.0, 10.0);
        assert!(!a.intersects(&b));
        assert_eq!(a.intersection(&b), None);
        assert_eq!(a.union(&b), Rect::new(0.0, 0.0, 20.0, 10.0));
    }

    #[test]
    fn a_scale_that_makes_no_sense_is_one() {
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(Scale::new(bad), Scale::ONE);
        }
        assert_eq!(Scale::new(1.5).of(2.0), 3.0);
    }
}
