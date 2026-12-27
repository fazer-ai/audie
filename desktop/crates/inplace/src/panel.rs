//! The window that draws the highlight, as a system has to provide it.

use crate::layout::Layout;
use crate::palette::Appearance;
use crate::space::{Scale, Space};
use crate::surface::WindowRef;

/// Everything the panel shows at once.
#[derive(Debug, Clone, PartialEq)]
pub struct PanelFrame<S: Space> {
    pub layout: Layout<S>,
    /// The window the text is in.
    pub window: WindowRef,
    pub scale: Scale,
}

/// A window with no border that never takes the focus and lets every click
/// through.
///
/// The highlight's worker calls it from its own thread, about 30 times a second
/// while a read goes on. A system that draws on another thread hands the frame
/// over and returns: a call here must not wait for the screen.
///
/// A panel is only told what changed: the same frame is never shown twice in a
/// row, nor is a hidden panel hidden again.
pub trait Panel<S: Space>: Send {
    /// Draws a frame in place of the one before. Its position and its shapes
    /// have to reach the screen together, or the word shows cut.
    fn show(&mut self, frame: &PanelFrame<S>);

    /// The frame on screen is still right. Where the panel sits right above the
    /// source window, put it there again: the source may have been raised, or
    /// another window moved over it, since.
    fn keep_above(&mut self, _window: &WindowRef) {}

    fn hide(&mut self);

    /// Whether the highlight is over dark or light apps. Asked at each segment.
    fn appearance(&self) -> Appearance;
}

/// A panel, with what it shows.
pub(crate) struct Shown<S: Space, P> {
    panel: P,
    frame: Option<PanelFrame<S>>,
}

impl<S: Space, P: Panel<S>> Shown<S, P> {
    pub(crate) fn new(panel: P) -> Self {
        Self { panel, frame: None }
    }

    pub(crate) fn appearance(&self) -> Appearance {
        self.panel.appearance()
    }

    pub(crate) fn show(&mut self, frame: PanelFrame<S>) {
        if self.frame.as_ref() == Some(&frame) {
            self.panel.keep_above(&frame.window);
        } else {
            self.panel.show(&frame);
            self.frame = Some(frame);
        }
    }

    pub(crate) fn hide(&mut self) {
        if self.frame.take().is_some() {
            self.panel.hide();
        }
    }

    /// Hides the panel whatever it was last told: a call to it may have been
    /// cut short.
    pub(crate) fn close(&mut self) {
        self.frame = None;
        self.panel.hide();
    }
}
