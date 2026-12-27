//! What this crate needs from the Mac, as traits. `sys` implements them with the real calls and the
//! tests with a Mac that is a struct, so everything that decides runs without a device.

use std::fmt;
use std::ops::Range;
use std::time::{Duration, Instant};

use audie_user_text::UserText;

/// All of it. One type, because the parts act on each other: a key press changes the clipboard.
pub(crate) trait Host: Trust + Desktop + Tree + Keyboard + Pasteboard + Clock {}

impl<T: Trust + Desktop + Tree + Keyboard + Pasteboard + Clock> Host for T {}

/// What the person allowed. The answer can change at any moment, so it is asked for every time.
pub(crate) trait Trust {
    /// For at least one app.
    fn trusted(&self) -> bool;
    /// For all of them. `None` before macOS 27.3, where trust has no limited form.
    fn trusted_for_all(&self) -> Option<bool>;
    fn trusted_for(&self, bundle: &str) -> bool;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct App {
    pub process: u32,
    pub bundle: Option<String>,
}

pub(crate) trait Desktop {
    fn front_app(&self) -> Option<App>;
    /// Some app is taking the keyboard for itself, as a password field does.
    fn secure_input(&self) -> bool;
}

/// Why an app did not say what was asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Silence {
    /// It answered that there is no such thing.
    Nothing,
    TimedOut,
    /// Not allowed, not supported or broken. Accessibility does not tell these apart reliably.
    Unknown,
}

/// The accessibility tree of the app in focus.
pub(crate) trait Tree {
    type Element;

    fn focused(&self) -> Result<Self::Element, Silence>;
    fn parent(&self, element: &Self::Element) -> Option<Self::Element>;
    fn process(&self, element: &Self::Element) -> Option<u32>;
    fn role(&self, element: &Self::Element) -> Option<String>;
    fn subrole(&self, element: &Self::Element) -> Option<String>;
    fn selected_text(&self, element: &Self::Element) -> Result<UserText, Silence>;
    /// The selection by text markers, the only way the body of a page in Safari gives it.
    fn marked_text(&self, element: &Self::Element) -> Result<UserText, Silence>;
    /// Where the selection is, in UTF-16 units. Empty when it is just the cursor.
    fn selected_range(&self, element: &Self::Element) -> Result<Range<usize>, Silence>;
    /// How long the text of the field is, in UTF-16 units.
    fn length(&self, element: &Self::Element) -> Result<usize, Silence>;
    fn text_in(&self, element: &Self::Element, range: Range<usize>) -> Result<UserText, Silence>;
}

/// A letter pressed with Command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Letter {
    C,
    V,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct KeyEvent {
    pub code: u16,
    pub down: bool,
    /// Whether the event says Command is held.
    pub command: bool,
}

/// The system could not make the event.
#[derive(Debug)]
pub(crate) struct NotPosted;

pub(crate) trait Keyboard {
    /// The key that gives `letter` with Command held, in the layout in use.
    fn key_for(&self, letter: Letter) -> Option<u16>;
    /// A modifier is down on the real keyboard.
    fn modifiers_held(&self) -> bool;
    fn post(&self, event: KeyEvent) -> Result<(), NotPosted>;
}

/// One thing on the clipboard, in each type it comes in.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Item(pub Vec<(String, Vec<u8>)>);

/// Everything on the clipboard, to put back.
#[derive(Clone, PartialEq, Eq, Default)]
pub(crate) struct Contents(pub Vec<Item>);

/// It is the user's, so it says only how much there is.
impl fmt::Debug for Contents {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Contents({} items)", self.0.len())
    }
}

/// The system does not let this app read the clipboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Unreadable;

pub(crate) trait Pasteboard {
    /// Goes up with every write, by any app.
    fn change_count(&self) -> isize;
    fn contents(&self) -> Result<Contents, Unreadable>;
    fn text(&self) -> Option<UserText>;
    fn replace(&self, contents: &Contents);
    /// Writes text that will be there for a moment, marked so clipboard histories skip it and kept
    /// off the person's other devices.
    fn write_passing(&self, text: &UserText);
}

pub(crate) trait Clock {
    fn now(&self) -> Instant;
    fn sleep(&self, time: Duration);
}
