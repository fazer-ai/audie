//! What this crate needs from the Mac, as traits. `sys` implements them with the real calls and the
//! tests with an app that is a struct, so everything that decides runs without a window.

use std::ops::Range;
use std::time::Instant;

use audie_inplace::chromium::{Family, ModeSwitch};
use audie_inplace::space::{AxPoints, Rect};
use audie_inplace::{SurfaceError, WindowState};
use audie_user_text::UserText;

/// All of it.
pub(crate) trait Host:
    Tree + Windows + Apps + Typefaces + Clone + Send + Sync + 'static
{
    fn now(&self) -> Instant;
}

/// A stretch of the text of an element, as the element takes it.
#[derive(Debug, Clone)]
pub(crate) enum Stretch<M> {
    /// UTF-16 units from the start of the element's text.
    Index(Range<u32>),
    Marked(M),
}

/// How long an app may take to answer about an element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Patience {
    /// Once, while a selection is looked for.
    Lookup,
    /// Many times a second, while it is read: an app that hangs costs a tick. Every element starts
    /// with it.
    Tick,
}

/// A step from a text marker of a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    /// To the end of the word after it, or of the word it is in.
    WordEnd,
    /// Back to the start of the word that ends there.
    WordStart,
    Character,
}

/// The font of a stretch of text. Chromium does not name it, and says only how it looks.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RunFont {
    pub name: Option<String>,
    pub size: f64,
    pub bold: bool,
    pub italic: bool,
}

/// The accessibility tree of the apps.
pub(crate) trait Tree {
    type Element: Clone + Send + 'static;
    /// A place in the text of a page.
    type Marker: Clone + Send + 'static;
    /// The text between two places.
    type Marked: Clone + Send + 'static;

    /// The element that has the keyboard, in whichever app.
    fn focused(&self) -> Option<Self::Element>;
    fn focused_in(&self, process: i32) -> Option<Self::Element>;
    fn set_patience(&self, element: &Self::Element, patience: Patience);

    fn process(&self, element: &Self::Element) -> Option<i32>;
    fn parent(&self, element: &Self::Element) -> Option<Self::Element>;
    fn children(&self, element: &Self::Element) -> Vec<Self::Element>;
    fn role(&self, element: &Self::Element) -> Option<String>;
    fn frame(&self, element: &Self::Element) -> Option<Rect<AxPoints>>;
    fn window(&self, element: &Self::Element) -> Option<WindowNumber>;

    /// Where the selection starts, for an element that counts its text.
    fn selection_start(&self, element: &Self::Element) -> Result<u32, SurfaceError>;
    fn selected(&self, element: &Self::Element) -> Result<Self::Marked, SurfaceError>;
    fn index_of(&self, element: &Self::Element, at: &Self::Marker) -> Result<u32, SurfaceError>;
    fn marked_at(
        &self,
        element: &Self::Element,
        range: Range<u32>,
    ) -> Result<Self::Marked, SurfaceError>;

    fn ends(&self, marked: &Self::Marked) -> (Self::Marker, Self::Marker);
    fn between(&self, from: &Self::Marker, to: &Self::Marker) -> Self::Marked;
    fn same_place(&self, a: &Self::Marker, b: &Self::Marker) -> bool;
    /// `None` when there is nothing further that way.
    fn step(
        &self,
        page: &Self::Element,
        step: Step,
        from: &Self::Marker,
    ) -> Result<Option<Self::Marker>, SurfaceError>;
    /// The element of the page that a place is in.
    fn element_at(
        &self,
        page: &Self::Element,
        at: &Self::Marker,
    ) -> Result<Option<Self::Element>, SurfaceError>;
    /// All the text of an element of the page.
    fn marked_in(
        &self,
        page: &Self::Element,
        element: &Self::Element,
    ) -> Result<Option<Self::Marked>, SurfaceError>;

    fn bounds(
        &self,
        element: &Self::Element,
        stretch: &Stretch<Self::Marked>,
    ) -> Result<Rect<AxPoints>, SurfaceError>;
    fn string(
        &self,
        element: &Self::Element,
        stretch: &Stretch<Self::Marked>,
    ) -> Result<String, SurfaceError>;
    /// `None` when the app does not say, or when more than one font runs through the stretch.
    fn font(&self, element: &Self::Element, stretch: &Stretch<Self::Marked>) -> Option<RunFont>;
}

/// The number the window server knows a window by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WindowNumber(pub u32);

/// A window in front of the one of the text, as the window server lists it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Front {
    pub window: WindowNumber,
    pub frame: Rect<AxPoints>,
    pub layer: i64,
    pub is_ours: bool,
}

/// A window that is over the one of the text, and where to ask whether it covers it: an overlay that
/// draws nothing there, or lets the mouse through, is listed as any other.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Candidate {
    pub window: WindowNumber,
    pub frame: Rect<AxPoints>,
    /// The middle of what the two windows share.
    pub at: (f64, f64),
    /// The one right in front of it, which the question leaves out with all the others before it.
    pub after: Option<WindowNumber>,
}

/// The layers over the one of the windows. From the one of the Dock on they are of the system, and
/// cover the whole screen with nothing drawn on them.
pub(crate) const FLOATING: i64 = 1;
pub(crate) const DOCK: i64 = 20;

/// The windows of other apps over `source`. `fronts` go from the front to the back.
pub(crate) fn candidates(fronts: &[Front], source: &Rect<AxPoints>) -> Vec<Candidate> {
    let mut after = None;
    let mut found = Vec::new();
    for front in fronts {
        let shared = front.frame.intersection(source);
        if let Some(shared) = shared.filter(|_| !front.is_ours && (0..DOCK).contains(&front.layer))
        {
            found.push(Candidate {
                window: front.window,
                frame: front.frame,
                at: (shared.x + shared.w / 2.0, shared.y + shared.h / 2.0),
                after,
            });
        }
        after = Some(front.window);
    }
    found
}

pub(crate) trait Windows {
    /// With what covers it, which costs more than the rest.
    fn window_state(&self, window: WindowNumber) -> WindowState<AxPoints>;
    fn screens(&self) -> Vec<Rect<AxPoints>>;
}

/// The running apps, and their accessibility modes.
pub(crate) trait Apps: ModeSwitch {
    fn front(&self) -> Option<i32>;
    /// `None` for an app that is not Chromium inside.
    fn family(&self, process: i32) -> Option<Family>;
    /// Whether there is nothing left to turn off: the app took it, or is gone.
    fn turn_off(&self, process: i32, family: Family) -> bool;
}

/// How a font is asked for by family.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Style {
    pub size: f64,
    pub bold: bool,
    pub italic: bool,
}

/// An installed font. `ascent` and `descent` are both positive, in points.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Face {
    pub name: String,
    pub family: String,
    pub ascent: f64,
    pub descent: f64,
    pub leading: f64,
    pub fixed: bool,
}

/// The fonts of this Mac. A font is the one that was asked for or none, never a substitute.
pub(crate) trait Typefaces {
    /// [`SYSTEM_FAMILY`](crate::font_guess::SYSTEM_FAMILY) is the system font. `None` too for a
    /// family with no such face: a made up bold or slant is not what apps draw.
    fn face(&self, family: &str, style: Style) -> Option<Face>;
    fn face_named(&self, name: &str, size: f64) -> Option<Face>;
    /// How wide each text is in a font.
    fn widths(&self, name: &str, size: f64, texts: &[&UserText]) -> Option<Vec<f64>>;
    /// Private families of the system are left out.
    fn families(&self) -> Vec<String>;
}
