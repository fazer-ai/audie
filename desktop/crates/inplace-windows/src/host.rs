//! What this crate needs from Windows, as traits. `sys` implements them with the real calls and the
//! tests with a desktop that is a struct.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use audie_inplace::space::{Physical, Rect, Scale};
use audie_inplace::{SurfaceError, WindowState};

use crate::face::Face;

/// What an app answers. No answer in time is `Failed`: it says nothing about the text.
pub(crate) type Answer<T> = Result<T, SurfaceError>;

/// A top level window, by its handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Window(pub isize);

/// This computer.
pub(crate) trait Desktop: Send {
    type Element: Element;

    fn focused(&self) -> Answer<Self::Element>;
    /// The window in front, which is the one the focused element is in, and its process.
    fn foreground(&self) -> Option<(Window, u32)>;
    fn window(&self, window: Window) -> WindowState<Physical>;
    fn displays(&self) -> Vec<Rect<Physical>>;
    /// The scale of the display a window is on.
    fn scale(&self, window: Window) -> Scale;
    /// How tall a line is in a font `size` pixels high.
    fn line_height(&self, face: &Face, size: f64) -> Option<f64>;
    /// Whether the window asked the system for a dark frame. `None` when it does not say.
    fn dark_window(&self, window: Window) -> Option<bool>;
    fn dark_system(&self) -> bool;
    fn now(&self) -> Instant;
    fn sleep(&self, time: Duration);
}

/// A node of the UI Automation tree.
pub(crate) trait Element: Sized + Send {
    type Passage: Passage;

    fn process(&self) -> Answer<u32>;
    /// `None` at the root.
    fn parent(&self) -> Answer<Option<Self>>;
    /// The selected passages. Empty when nothing is selected or the element has no text.
    fn selections(&self) -> Answer<Vec<Self::Passage>>;
    /// All of its text, `None` when it has none.
    fn whole(&self) -> Answer<Option<Self::Passage>>;
    fn frame(&self) -> Option<Rect<Physical>>;
    /// The toolkit it is made with ("Chrome", "Win32", "WPF").
    fn framework(&self) -> String;
    fn class(&self) -> String;
}

/// One of the two ends of a passage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum End {
    First,
    Last,
}

/// A stretch of the text of an app. It keeps to its text when the app scrolls.
pub(crate) trait Passage: Sized + Send {
    fn copy(&self) -> Answer<Self>;
    fn text(&self) -> Answer<String>;
    /// One rectangle per line, or per run of one style. Empty when it does not show.
    fn rects(&self) -> Answer<Vec<Rect<Physical>>>;
    /// Moves an end by characters, forward when positive, and answers how many it moved. What
    /// counts as one character changes from app to app.
    fn step(&self, end: End, by: i32) -> Answer<i32>;
    /// Moves an end to where `to` of `other` is. An end that passes the other one takes it along.
    fn meet(&self, end: End, other: &Self, to: End) -> Answer<()>;
    /// `None` when the app does not say, or it is not one font.
    fn font(&self) -> Option<PassageFont>;
    /// The colors of the text and of what is behind it.
    fn colors(&self) -> Option<TextColors>;
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PassageFont {
    pub face: Face,
    /// 72 to the inch.
    pub points: f64,
}

/// Each `0x00bbggrr`, as Windows writes a color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TextColors {
    pub ink: u32,
    pub paper: u32,
}

/// The window a text is in, for the panel to go over.
#[derive(Debug, Clone)]
pub(crate) struct Source {
    pub window: Window,
    /// The text is drawn by GDI, which places letters on whole pixels.
    pub gdi_text: bool,
    /// Windows did not let the panel go there. Shared with the surface, so that the text is shown
    /// elsewhere instead.
    refused: Arc<AtomicBool>,
}

impl Source {
    pub(crate) fn new(window: Window, gdi_text: bool) -> Self {
        Self {
            window,
            gdi_text,
            refused: Arc::default(),
        }
    }

    pub(crate) fn refuse(&self) {
        self.refused.store(true, Ordering::Relaxed);
    }

    pub(crate) fn refused(&self) -> bool {
        self.refused.load(Ordering::Relaxed)
    }
}

impl PartialEq for Source {
    fn eq(&self, other: &Self) -> bool {
        self.window == other.window && self.gdi_text == other.gdi_text
    }
}

/// The window a picture is in, which is looked up again at each look.
#[derive(Default)]
pub(crate) struct LastSource(Mutex<Option<Source>>);

impl LastSource {
    /// The same one while the window is the same, so that what Windows refused stays known.
    pub(crate) fn of(&self, window: Window) -> Source {
        let mut last = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let same = last.take().filter(|source| source.window == window);
        last.insert(same.unwrap_or_else(|| Source::new(window, false)))
            .clone()
    }
}

/// A window that shows, for what this app has on the screen.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Shown {
    pub window: Window,
    pub frame: Rect<Physical>,
    pub is_ours: bool,
    pub look: Look,
}

/// Whether what is behind a window shows through it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Look {
    Opaque,
    Clear,
    /// It may be clear in any part of it, and Windows does not tell which.
    Unknown,
}

/// Where this app is on the screen, without what the windows of other apps are over. `windows` go from
/// the front to the back.
pub(crate) fn in_sight(windows: &[Shown]) -> Vec<Rect<Physical>> {
    let mut over: Vec<Rect<Physical>> = Vec::new();
    let mut ours = Vec::new();
    for window in windows {
        if window.is_ours {
            let parts = over.iter().fold(vec![window.frame], |parts, over| {
                parts.iter().flat_map(|part| without(part, over)).collect()
            });
            ours.extend(parts);
        } else if window.look == Look::Opaque {
            over.push(window.frame);
        }
    }
    ours
}

/// What the windows of other apps cover of `text`, the window in front of which `windows` are. Ours
/// come and go over a text, with what is read from it. `hit` is the window that a click at a place
/// goes to, which is not one that is clear there.
pub(crate) fn covers(
    windows: &[Shown],
    text: &Rect<Physical>,
    hit: impl Fn(f64, f64) -> Option<Window>,
) -> Vec<Rect<Physical>> {
    let mut before: Vec<Rect<Physical>> = Vec::new();
    let mut covers = Vec::new();
    for shown in windows {
        let Some(common) = shown.frame.intersection(text) else {
            continue;
        };
        let hides = match shown.look {
            Look::Opaque => true,
            Look::Clear => false,
            Look::Unknown if shown.is_ours => true,
            Look::Unknown => {
                middle(&common, &before).is_some_and(|(x, y)| hit(x, y) == Some(shown.window))
            }
        };
        if hides {
            before.push(shown.frame);
            if !shown.is_ours {
                covers.push(shown.frame);
            }
        }
    }
    covers
}

/// The middle of the largest part of `area` that the windows in front of it leave.
fn middle(area: &Rect<Physical>, before: &[Rect<Physical>]) -> Option<(f64, f64)> {
    let parts = before.iter().fold(vec![*area], |parts, over| {
        parts.iter().flat_map(|part| without(part, over)).collect()
    });
    let size = |part: &Rect<Physical>| part.w * part.h;
    let largest = parts.iter().max_by(|a, b| size(a).total_cmp(&size(b)))?;
    Some((largest.x + largest.w / 2.0, largest.y + largest.h / 2.0))
}

/// What is left of `part`: above `over`, below it, and at its sides.
fn without(part: &Rect<Physical>, over: &Rect<Physical>) -> Vec<Rect<Physical>> {
    let Some(gone) = part.intersection(over) else {
        return vec![*part];
    };
    let sides = [
        Rect::new(part.x, part.y, part.w, gone.y - part.y),
        Rect::new(part.x, gone.max_y(), part.w, part.max_y() - gone.max_y()),
        Rect::new(part.x, gone.y, gone.x - part.x, gone.h),
        Rect::new(gone.max_x(), gone.y, part.max_x() - gone.max_x(), gone.h),
    ];
    sides.into_iter().filter(|side| !side.is_empty()).collect()
}
