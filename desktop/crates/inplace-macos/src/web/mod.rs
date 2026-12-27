//! The text of a selection in a page of a Chromium browser or an Electron app, placed by walking
//! the page's words ([`word_walk`](audie_inplace::word_walk)).

mod fonts;
mod page;

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use audie_inplace::chromium::Family;
use audie_inplace::ink::WordFont;
use audie_inplace::space::{AxPoints, Rect};
use audie_inplace::word_walk::WordWalk;
use audie_inplace::{Bounds, SurfaceError, TextSurface, WindowRef, WindowState, same_text};
use audie_user_text::UserText;

use crate::host::{Host, Patience, Stretch, WindowNumber};
use crate::modes::Modes;
use crate::view;
use fonts::{PageFonts, Placed};
use page::Page;

/// How long after the selection is read the page may still start giving rectangles: Chromium
/// applies the mode about two seconds after it is asked for, three on a heavy page, and then builds
/// again what it exposes.
const WARMUP: Duration = Duration::from_secs(10);

pub(crate) struct WebText<H: Host> {
    host: H,
    modes: Arc<Modes<H>>,
    process: i32,
    family: Family,
    page: Page<H>,
    /// What holds the selection: the page, or the field the selection is in.
    element: H::Element,
    window: WindowNumber,
    walk: RefCell<WordWalk<H::Marker>>,
    fonts: RefCell<PageFonts>,
    warm_until: Instant,
    /// The page gave a rectangle: an empty one now means that its mode went away.
    placed: Cell<bool>,
}

impl<H: Host> WebText<H> {
    /// `text` as the selection of `page`, or `None` when the page does not give the same selection
    /// through its markers.
    pub(crate) fn find(
        host: &H,
        modes: &Arc<Modes<H>>,
        process: i32,
        family: Family,
        page: H::Element,
        element: &H::Element,
        text: &str,
    ) -> Option<Self> {
        let window = host.window(element)?;
        let selected = host.selected(&page).ok()?;
        let (start, end) = host.ends(&selected);
        let app = host.string(&page, &Stretch::Marked(selected)).ok()?;
        if !same_text(&app, text) {
            tracing::debug!("in-place highlight: the page has another selection");
            return None;
        }
        host.set_patience(&page, Patience::Tick);
        Some(Self {
            modes: Arc::clone(modes),
            process,
            family,
            page: Page::new(host.clone(), page),
            element: element.clone(),
            window,
            walk: RefCell::new(WordWalk::new(text, start, end)),
            fonts: RefCell::new(PageFonts::new(UserText::new(text))),
            warm_until: host.now() + WARMUP,
            placed: Cell::new(false),
            host: host.clone(),
        })
    }

    fn stretch(&self, range: Range<u32>) -> Result<Stretch<H::Marked>, SurfaceError> {
        let (from, to) = self
            .walk
            .borrow_mut()
            .markers(&self.page, range)?
            .ok_or(SurfaceError::Failed)?;
        Ok(Stretch::Marked(self.host.between(&from, &to)))
    }

    fn rectangle(&self, range: Range<u32>) -> Result<Rect<AxPoints>, SurfaceError> {
        self.host.bounds(self.page.element(), &self.stretch(range)?)
    }

    /// A range with its text and its font, as the page gives them.
    fn place(&self, range: Range<u32>) -> Option<Placed> {
        let stretch = self.stretch(range).ok()?;
        let page = self.page.element();
        Some(Placed {
            rect: self.host.bounds(page, &stretch).ok()?,
            text: UserText::new(self.host.string(page, &stretch).ok()?),
            font: self.host.font(page, &stretch)?,
        })
    }

    /// Whether the page stopped giving rectangles because someone else turned its mode off.
    fn mode_lost(&self) -> bool {
        self.placed.get() && self.modes.rectangles_lost(self.process, self.family)
    }

    /// The highlight is over for this selection: the mode is not turned on again while the same
    /// reading goes on.
    fn gone(&self) -> SurfaceError {
        tracing::debug!(
            process = self.process,
            "in-place highlight: the page stopped giving rectangles"
        );
        SurfaceError::Gone
    }
}

impl<H: Host> TextSurface<AxPoints> for WebText<H> {
    fn bounds(&self, range: Range<u32>) -> Result<Rect<AxPoints>, SurfaceError> {
        match self.rectangle(range) {
            // An empty rectangle after a real one: the mode is gone, most likely turned off by
            // another app (a window manager does it around a resize).
            Ok(rect) if rect.is_empty() && self.placed.get() => {
                // Whether that is so or not, this selection is done.
                self.mode_lost();
                Err(self.gone())
            }
            Ok(rect) => {
                self.placed.set(!rect.is_empty());
                Ok(rect)
            }
            // Without the mode Chromium also refuses the questions about markers. Any other failure
            // is worth asking again.
            Err(SurfaceError::Failed) if self.mode_lost() => Err(self.gone()),
            Err(error) => Err(error),
        }
    }

    fn string(&self, range: Range<u32>) -> Result<String, SurfaceError> {
        self.host.string(self.page.element(), &self.stretch(range)?)
    }

    fn font(&self, range: Range<u32>) -> Option<WordFont> {
        self.fonts
            .borrow_mut()
            .font(&self.host, range, |range| self.place(range))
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
