//! What this crate needs from Windows, as traits. `sys` implements them with the real calls and the
//! tests with a Windows that is a struct, so everything that decides runs without a device.

use std::fmt;
use std::time::{Duration, Instant};

use audie_platform::Surroundings;
use audie_user_text::UserText;

use crate::focus::Selected;

/// All of it. One type, because the parts act on each other: a key press changes the clipboard.
pub(crate) trait Host: Desktop + Focus + Keyboard + Board + Clock {}

impl<T: Desktop + Focus + Keyboard + Board + Clock> Host for T {}

/// A window of another app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Window {
    pub handle: isize,
    pub process: u32,
    /// The kind of window, by the name its app registered. Not the title.
    pub class: String,
}

/// How much a process may do, which is also who may send it keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Integrity {
    Level(u32),
    /// Windows refused the question, as it does for a process elevated by another account.
    Refused,
    Unknown,
}

pub(crate) trait Desktop {
    fn front_window(&self) -> Option<Window>;
    fn integrity(&self, process: u32) -> Integrity;
    fn own_integrity(&self) -> Option<u32>;
    /// The name of the file a process runs, such as `Code.exe`.
    fn program(&self, process: u32) -> Option<String>;
}

/// The field in focus. The answers come from [`crate::focus`], on the thread that may ask an app.
pub(crate) trait Focus {
    fn selection(&self) -> Selected;
    fn is_protected(&self) -> bool;
    fn surroundings(&self) -> Option<Surroundings>;
}

/// Why an app did not say what was asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Silence {
    /// It answered that there is no such thing.
    Nothing,
    TimedOut,
    /// Not supported or broken.
    Unknown,
}

/// The UI Automation tree of the app in focus.
pub(crate) trait Tree {
    type Element;

    fn focused(&self) -> Result<Self::Element, Silence>;
    fn parent(&self, element: &Self::Element) -> Option<Self::Element>;
    fn process(&self, element: &Self::Element) -> Option<u32>;
    fn is_password(&self, element: &Self::Element) -> Result<bool, Silence>;
    /// Who draws the element: "Win32", "Chrome", "Gecko".
    fn framework(&self, element: &Self::Element) -> Option<String>;
    fn selected_text(&self, element: &Self::Element) -> Result<String, Silence>;
    /// Up to `reach` characters on each side of the selection, inside the element.
    fn around(&self, element: &Self::Element, reach: i32) -> Result<(String, String), Silence>;
}

/// A key as Windows names it (`VK_*`), going down or up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Stroke {
    pub key: u16,
    pub down: bool,
}

/// The system took fewer keys than it was given.
#[derive(Debug)]
pub(crate) struct NotPosted;

pub(crate) trait Keyboard {
    /// The modifiers that are down now, each side of the keyboard by its own name.
    fn modifiers_held(&self) -> Vec<u16>;
    /// All of them in a row, with no key of the user in between.
    fn post(&self, strokes: &[Stroke]) -> Result<(), NotPosted>;
}

/// What is on the clipboard: each format with its bytes, in the order the app offered them.
#[derive(Clone, PartialEq, Eq, Default)]
pub(crate) struct Contents(pub Vec<(u32, Vec<u8>)>);

/// It is the user's, so it says only how much there is.
impl fmt::Debug for Contents {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Contents({} formats)", self.0.len())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BoardError {
    /// Another app has the clipboard open.
    Busy,
    Failed,
}

/// Something read from the clipboard, and the number the clipboard had then.
#[derive(Debug)]
pub(crate) struct Seen<T> {
    pub value: T,
    pub sequence: u32,
}

/// How to tell that nobody wrote to the clipboard since.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum State {
    /// It still has this number.
    Numbered(u32),
    /// It still has the mark of this write of ours. The number would not do: it moves once more when
    /// the clipboard closes, and by then somebody else may have written.
    Ours(u32),
}

/// The clipboard. Each call opens it once, and nobody else can write while it is open.
pub(crate) trait Board {
    /// Changes with every write, by any app, and by more than one each time.
    fn sequence(&self) -> u32;
    fn contents(&self) -> Result<Seen<Contents>, BoardError>;
    fn text(&self) -> Result<Seen<Option<UserText>>, BoardError>;
    /// Writes `contents` if nobody wrote since `state`, marked so that clipboard histories skip them.
    /// Gives the new state, or `None` when somebody did and nothing was written.
    fn replace(&self, contents: &Contents, state: State) -> Result<Option<State>, BoardError>;
}

pub(crate) trait Clock {
    fn now(&self) -> Instant;
    fn sleep(&self, time: Duration);
}
