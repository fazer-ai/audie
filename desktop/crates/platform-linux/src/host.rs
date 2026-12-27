//! What this crate needs from Ubuntu, as traits. `sys` implements them with the real calls and the
//! tests with a desktop that is a struct, so everything that decides runs without one.

use std::fmt;
use std::ops::Range;
use std::time::{Duration, Instant};

use audie_platform::PlatformError;
use audie_user_text::UserText;

/// All of it. One type, because the parts act on each other: a key press changes the clipboard.
pub(crate) trait Host: Tree + Board + Keyboard + Clock {}

impl<T: Tree + Board + Keyboard + Clock> Host for T {}

/// Why an app did not say what was asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Silence {
    TimedOut,
    /// Not supported, refused, gone or broken.
    Refused,
}

pub(crate) type Answer<T> = Result<T, Silence>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    Password,
    Terminal,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct States {
    /// The window the person is in.
    pub active: bool,
    pub focused: bool,
    pub showing: bool,
}

/// AT-SPI. Every call goes to another program and has a time limit of its own.
///
/// Offsets are the app's: code points of its text, or UTF-16 units in Firefox.
pub(crate) trait Tree {
    type Node: Clone + PartialEq;

    fn apps(&self) -> Answer<Vec<Self::Node>>;
    fn children(&self, node: &Self::Node) -> Answer<Vec<Self::Node>>;
    fn states(&self, node: &Self::Node) -> Answer<States>;
    fn role(&self, node: &Self::Node) -> Answer<Role>;
    /// What draws the app: "gtk", "GTK", "Chromium", "Gecko".
    fn toolkit(&self, node: &Self::Node) -> Answer<String>;
    fn process(&self, node: &Self::Node) -> Answer<u32>;
    /// The object in focus inside `window`, when the app can look for it itself.
    fn find_focused(&self, window: &Self::Node) -> Answer<Option<Self::Node>>;

    /// `None` when the object says nothing is selected in it.
    fn selected(&self, node: &Self::Node) -> Answer<Option<Range<i32>>>;
    fn caret(&self, node: &Self::Node) -> Answer<i32>;
    fn length(&self, node: &Self::Node) -> Answer<i32>;
    fn text(&self, node: &Self::Node, range: Range<i32>) -> Answer<UserText>;
}

/// The two selections of X11, which GNOME keeps equal to the ones of Wayland.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Which {
    /// The text last selected in any app, there without a copy.
    Primary,
    Clipboard,
}

/// One format of what is on a selection. The numbers are atoms of the X server.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Item {
    pub target: u32,
    pub kind: u32,
    /// 8, 16 or 32 bits.
    pub format: u8,
    pub data: Vec<u8>,
}

/// Everything on a selection, to put back.
#[derive(Clone, PartialEq, Eq, Default)]
pub(crate) struct Contents(pub Vec<Item>);

/// It is the person's, so it says only how much there is.
impl fmt::Debug for Contents {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Contents({} formats)", self.0.len())
    }
}

pub(crate) trait Board {
    /// `None` when there is no text on it.
    fn text_of(&self, which: Which) -> Answer<Option<UserText>>;
    fn contents(&self, which: Which) -> Answer<Contents>;
    /// Puts `contents` back. With nothing in them the selection is left with no owner.
    fn replace(&self, which: Which, contents: &Contents) -> Answer<()>;
    /// Writes text that will be there for a moment, marked so clipboard histories skip it. Returns
    /// when the app in focus can see it.
    fn write_passing(&self, which: Which, text: &UserText) -> Answer<()>;
    /// Nobody wrote after this app did.
    fn is_ours(&self, which: Which) -> bool;
}

/// The keys that paste, and the ones that send what was pasted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Chord {
    CtrlV,
    CtrlShiftV,
    ShiftInsert,
    Enter,
    CtrlEnter,
}

pub(crate) trait Keyboard {
    /// Gets the permission to press keys, for as long as it takes to press one.
    fn open(&self) -> Result<(), PlatformError>;
    fn press(&self, chord: Chord) -> Result<(), PlatformError>;
    fn close(&self);
    /// A modifier is down on the real keyboard. Wayland does not say, and then it is false.
    fn modifiers_held(&self) -> bool;
}

pub(crate) trait Clock {
    fn now(&self) -> Instant;
    fn sleep(&self, time: Duration);
}
