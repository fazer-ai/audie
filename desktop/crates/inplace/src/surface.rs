//! What a system has to answer about the text of another app.

use std::any::Any;
use std::fmt;
use std::ops::Range;
use std::sync::Arc;

use crate::ink::WordFont;
use crate::plausible::Bounds;
use crate::space::{Rect, Space};

/// What a query to the source app can fail with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceError {
    /// The element holding the text no longer exists.
    Gone,
    /// No answer this time (a timeout, an error).
    Failed,
}

/// Where the source window is.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowState<S: Space> {
    pub frame: Option<Rect<S>>,
    /// False when minimized or on another workspace.
    pub onscreen: bool,
    /// The windows that cover the source window. A word under one of these is
    /// not drawn, and its text is shown elsewhere.
    pub occluders: Vec<Rect<S>>,
}

impl<S: Space> WindowState<S> {
    /// Whether something covers a part of `rect`.
    pub fn occluded(&self, rect: &Rect<S>) -> bool {
        self.occluders.iter().any(|o| o.intersects(rect))
    }
}

/// The source window, as the system that found it names it. The highlight only
/// carries it from the surface to the panel, which knows the type inside.
#[derive(Clone)]
pub struct WindowRef(Arc<dyn Handle>);

trait Handle: Any + fmt::Debug + Send + Sync {
    fn same(&self, other: &dyn Handle) -> bool;
}

impl<T: Any + fmt::Debug + PartialEq + Send + Sync> Handle for T {
    fn same(&self, other: &dyn Handle) -> bool {
        let other: &dyn Any = other;
        other.downcast_ref::<T>().is_some_and(|other| self == other)
    }
}

impl WindowRef {
    pub fn new<T: Any + fmt::Debug + PartialEq + Send + Sync>(handle: T) -> Self {
        Self(Arc::new(handle))
    }

    /// The handle, when it is a `T`.
    pub fn get<T: Any>(&self) -> Option<&T> {
        let handle: &dyn Any = &*self.0;
        handle.downcast_ref()
    }
}

impl PartialEq for WindowRef {
    fn eq(&self, other: &Self) -> bool {
        self.0.same(&*other.0)
    }
}

impl fmt::Debug for WindowRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// The text of the source app around a selection. Ranges are UTF-16, relative
/// to the start of the selection.
///
/// Only the highlight's worker thread calls it. Each call has to come back
/// soon: the worker follows the reading, and a system with no time limit of its
/// own on such a call has to set one.
pub trait TextSurface<S: Space>: Send {
    fn bounds(&self, range: Range<u32>) -> Result<Rect<S>, SurfaceError>;

    fn string(&self, range: Range<u32>) -> Result<String, SurfaceError>;

    /// The font of a range, when the app says and it is one font through the
    /// range. The strong marker redraws the word in it.
    fn font(&self, _range: Range<u32>) -> Option<WordFont> {
        None
    }

    /// The element's frame, its visible part, the screens and the scale there.
    fn bounds_context(&self) -> Bounds<S>;

    fn window(&self) -> WindowState<S>;

    fn window_ref(&self) -> WindowRef;

    /// Whether the app may still start giving the rectangles it does not give
    /// yet (a Chromium page turning on its complete accessibility mode, a
    /// browser on Ubuntu whose first answer has no size). Until it stops
    /// warming up, a first word that is not where it should be is asked again,
    /// and the text is shown elsewhere meanwhile.
    fn warming(&self) -> bool {
        false
    }

    /// Whether the answers change with what is on the screen, and not only when
    /// the window or the text moves. A sentence of such a text is asked for with
    /// [`in_sight`](Self::in_sight), again and again.
    fn looks(&self) -> bool {
        false
    }

    /// The rectangles of some words at one moment. `None` when one of them is not
    /// where it was. A word that never had a place is left out.
    fn in_sight(&self, _words: &[Range<u32>]) -> Option<Vec<Rect<S>>> {
        None
    }

    /// The text is not asked for until [`wake`](Self::wake). Whether something
    /// stopped with that, and the mark with it.
    fn rest(&self) -> bool {
        false
    }

    fn wake(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::space::Stage;

    #[test]
    fn window_references_compare_the_handle_inside() {
        let a = WindowRef::new(42_u32);
        assert_eq!(a, WindowRef::new(42_u32));
        assert_ne!(a, WindowRef::new(43_u32));
        // The same number under another type is another system's handle.
        assert_ne!(a, WindowRef::new(42_isize));
        assert_eq!(a.get::<u32>(), Some(&42));
        assert_eq!(a.get::<isize>(), None);
    }

    #[test]
    fn a_window_over_another_part_of_the_source_does_not_cover_the_word() {
        let window: WindowState<Stage> = WindowState {
            frame: Some(Rect::new(0.0, 0.0, 800.0, 600.0)),
            onscreen: true,
            occluders: vec![Rect::new(400.0, 300.0, 600.0, 400.0)],
        };
        assert!(!window.occluded(&Rect::new(100.0, 100.0, 40.0, 16.0)));
        assert!(window.occluded(&Rect::new(380.0, 310.0, 40.0, 16.0)));
    }
}
