//! What a system has to provide.

use crate::view::Action;

/// The window of the bar: no border, over the other apps, on every desktop, and never focused, not
/// even by a click on it. The picture says what is transparent, and a click there goes through to
/// the app below where the system allows it.
///
/// It is told what to show from one thread, about 30 times a second at most, and never makes that
/// thread wait for the screen. Pointer events come through the function it was opened with, from any
/// thread.
pub trait BarWindow: Send {
    /// How many pixels a point has on the screen where the bar goes next. The picture is drawn at
    /// this scale.
    fn scale(&self) -> f64;

    /// Puts the picture up, in place of the one before. While the bar is up it stays on the same
    /// screen, and it goes to `spot`, outside of the task bar, the dock and the menu bar.
    ///
    /// `controls` are the buttons of the picture, for a screen reader to find and press. Nothing of
    /// them is announced, or it would talk over the voice of a reading. There are none left after
    /// [`Self::hide`].
    fn show(&mut self, picture: Picture, controls: Vec<Control>, spot: Spot);

    fn hide(&mut self);
}

/// A place along one side of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// The left, or the top.
    Start,
    Middle,
    /// The right, or the bottom.
    End,
}

impl Side {
    /// How much of the room that is left over goes before a thing.
    #[must_use]
    pub const fn share(self) -> f32 {
        match self {
            Self::Start => 0.0,
            Self::Middle => 0.5,
            Self::End => 1.0,
        }
    }

    /// Where a thing of `size` pixels starts in `room`, `gap` away from the ends.
    #[must_use]
    pub const fn place(self, room: i32, size: i32, gap: i32) -> i32 {
        match self {
            Self::Start => gap,
            Self::Middle => (room - size) / 2,
            Self::End => room - gap - size,
        }
    }
}

/// Where the bar goes on the screen: a corner, the middle of an spot, or the center.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spot {
    pub across: Side,
    pub down: Side,
}

impl Spot {
    pub const TOP: Self = Self::new(Side::Middle, Side::Start);
    pub const BOTTOM: Self = Self::new(Side::Middle, Side::End);

    #[must_use]
    pub const fn new(across: Side, down: Side) -> Self {
        Self { across, down }
    }
}

impl Default for Spot {
    fn default() -> Self {
        Self::BOTTOM
    }
}

/// Rows from the top, red, green, blue and alpha, with the colors already multiplied by the alpha.
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// A button of the picture, in words.
#[derive(Debug, Clone, PartialEq)]
pub struct Control {
    pub action: Action,
    pub name: String,
    /// In pixels of the picture, from its top left corner.
    pub area: Area,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Area {
    pub(crate) fn contains(&self, x: f32, y: f32) -> bool {
        (self.x..self.x + self.width).contains(&x) && (self.y..self.y + self.height).contains(&y)
    }
}

/// In pixels of the picture, from its top left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PointerEvent {
    Moved {
        x: f64,
        y: f64,
    },
    Left,
    Pressed {
        x: f64,
        y: f64,
    },
    Released {
        x: f64,
        y: f64,
    },
    /// A [`Control`] was pressed with no pointer, as a screen reader does.
    Chosen(Action),
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Picture({}x{})", self.width, self.height)
    }
}
