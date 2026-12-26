//! The text of an element that counts its own characters: a text view, a field, a terminal, and the
//! body of a page in Safari.

use std::ops::Range;
use std::time::{Duration, Instant};

use audie_inplace::ink::WordFont;
use audie_inplace::space::{AxPoints, Rect};
use audie_inplace::{Bounds, SurfaceError, TextSurface, WindowRef, WindowState, same_text};
use audie_timeline::Utf16Index;

use crate::host::{Host, Stretch, WindowNumber};
use crate::view;

/// A window with a page in it that is asked for the first time gives the text before it knows where
/// the words are.
const WARM_UP: Duration = Duration::from_secs(3);

/// What a range of the text is asked with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Path {
    Index,
    /// Safari has no index for the selection of a page, only markers that can be made from one.
    Marker,
}

pub(crate) struct NativeText<H: Host> {
    host: H,
    element: H::Element,
    window: WindowNumber,
    path: Path,
    /// Where the selection starts in the text of the element.
    start: u32,
    warm_until: Instant,
}

impl<H: Host> NativeText<H> {
    /// `text` as the selection of `element`, or `None` when the app does not give `text` back for
    /// the place it says the selection is.
    pub(crate) fn find(host: &H, element: H::Element, text: &str) -> Option<Self> {
        let window = host.window(&element)?;
        [Path::Index, Path::Marker].into_iter().find_map(|path| {
            let start = selection_start(host, &element, path).ok()?;
            let found = Self {
                host: host.clone(),
                element: element.clone(),
                window,
                path,
                start,
                warm_until: host.now() + WARM_UP,
            };
            let app = found.string(0..Utf16Index::new(text).u16_len()).ok()?;
            same_text(&app, text).then_some(found)
        })
    }

    fn stretch(&self, range: Range<u32>) -> Result<Stretch<H::Marked>, SurfaceError> {
        let at = |offset| self.start.checked_add(offset).ok_or(SurfaceError::Failed);
        let range = at(range.start)?..at(range.end)?;
        Ok(match self.path {
            Path::Index => Stretch::Index(range),
            Path::Marker => Stretch::Marked(self.host.marked_at(&self.element, range)?),
        })
    }
}

fn selection_start<H: Host>(
    host: &H,
    element: &H::Element,
    path: Path,
) -> Result<u32, SurfaceError> {
    match path {
        Path::Index => host.selection_start(element),
        Path::Marker => {
            let (start, _) = host.ends(&host.selected(element)?);
            host.index_of(element, &start)
        }
    }
}

impl<H: Host> TextSurface<AxPoints> for NativeText<H> {
    fn bounds(&self, range: Range<u32>) -> Result<Rect<AxPoints>, SurfaceError> {
        self.host.bounds(&self.element, &self.stretch(range)?)
    }

    fn string(&self, range: Range<u32>) -> Result<String, SurfaceError> {
        self.host.string(&self.element, &self.stretch(range)?)
    }

    fn font(&self, range: Range<u32>) -> Option<WordFont> {
        let font = self.host.font(&self.element, &self.stretch(range).ok()?)?;
        Some(WordFont {
            name: font.name?,
            size: font.size,
            baseline: None,
        })
    }

    fn bounds_context(&self) -> Bounds<AxPoints> {
        view::bounds(&self.host, &self.element)
    }

    fn window(&self) -> WindowState<AxPoints> {
        self.host.window_state(self.window)
    }

    fn window_ref(&self) -> WindowRef {
        WindowRef::new(self.window)
    }

    fn warming(&self) -> bool {
        self.host.now() < self.warm_until
    }
}
