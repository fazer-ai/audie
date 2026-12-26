//! What this crate needs from the desktop, as traits. `sys` implements them with the real calls and
//! the tests with a desktop that is a struct, so everything that decides runs without one.

use std::ops::Range;
use std::time::Instant;

use audie_inplace::SurfaceError;
use audie_inplace::gnome::CoordType;
use audie_inplace::space::{AtSpi, Rect};

use crate::monitors::Monitors;

/// All of it. One type, because a lookup asks one part to understand the other.
pub(crate) trait Host: Tree + Desktop + Send + 'static {}

impl<T: Tree + Desktop + Send + 'static> Host for T {}

/// An object of the accessibility tree: a connection of the bus and a path in it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Node {
    pub(crate) bus: String,
    pub(crate) path: String,
}

/// Why an app did not answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Silence {
    /// The object, or the app itself, no longer exists.
    Gone,
    TimedOut,
    /// Not supported, refused or broken.
    Refused,
}

impl From<Silence> for SurfaceError {
    fn from(silence: Silence) -> Self {
        match silence {
            Silence::Gone => Self::Gone,
            Silence::TimedOut | Silence::Refused => Self::Failed,
        }
    }
}

pub(crate) type Answer<T> = Result<T, Silence>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct States {
    /// The window the user is in.
    pub(crate) active: bool,
    pub(crate) focused: bool,
    pub(crate) showing: bool,
}

/// What an app says it is.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct AppInfo {
    pub(crate) name: String,
    pub(crate) toolkit: String,
}

/// AT-SPI. Every call goes to another program and has a time limit of its own.
///
/// Offsets are the app's: code points of the text it answers with.
pub(crate) trait Tree {
    /// The apps that describe themselves, the Shell among them.
    fn apps(&self) -> Answer<Vec<Node>>;
    fn app_info(&self, app: &Node) -> Answer<AppInfo>;
    fn process(&self, app: &Node) -> Answer<u32>;

    fn children(&self, node: &Node) -> Answer<Vec<Node>>;
    /// `None` at the top of the tree.
    fn parent(&self, node: &Node) -> Answer<Option<Node>>;
    /// Whether it may show only a part of what is inside it.
    fn is_viewport(&self, node: &Node) -> Answer<bool>;
    fn states(&self, node: &Node) -> Answer<States>;
    /// Asked only for what it does: it makes Chromium start describing a page.
    fn poke(&self, node: &Node) -> Answer<()>;
    /// The focused object under `root`, when the app can look for it itself.
    fn find_focused(&self, root: &Node) -> Answer<Option<Node>>;
    fn extents(&self, node: &Node, from: CoordType) -> Answer<Rect<AtSpi>>;

    /// `None` when nothing is selected in the object.
    fn selection(&self, node: &Node) -> Answer<Option<Range<i32>>>;
    fn length(&self, node: &Node) -> Answer<i32>;
    /// `i32::MAX` ends the range where the text does.
    fn text(&self, node: &Node, range: Range<i32>) -> Answer<String>;
    /// The object that stands at `offset` of the text of `node`.
    fn embedded(&self, node: &Node, offset: i32) -> Answer<Node>;
    fn range_extents(&self, node: &Node, range: Range<i32>, from: CoordType)
    -> Answer<Rect<AtSpi>>;
}

/// GNOME, XWayland and the clock.
pub(crate) trait Desktop {
    /// The major version of GNOME Shell.
    fn shell_version(&self) -> Option<u32>;
    fn monitors(&self) -> Option<Monitors>;
    /// Width of the root window of the X server, in its pixels.
    fn x11_width(&self) -> f64;
    /// Whether the window in focus is of an X11 app.
    fn x11_focused(&self) -> Option<bool>;
    fn now(&self) -> Instant;
}

/// The time a lookup has. Each call has a limit, and a tree has any number of calls in it.
pub(crate) struct Deadline(pub(crate) Instant);

impl Deadline {
    pub(crate) fn passed(&self, host: &impl Desktop) -> bool {
        host.now() >= self.0
    }
}
