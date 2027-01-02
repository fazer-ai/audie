//! What the app uses.

use std::io;
use std::sync::{Arc, Mutex, PoisonError};

use audie_inplace::capability::{Capability, Reason};
use audie_inplace::palette::Appearance;
use audie_inplace::{
    HighlightOptions, Highlighter, InPlaceHighlight, ReadingEvent, TextSurface, space,
};
use audie_platform::picture::Picture;

use crate::locate::{Located, locate};
use crate::surface::Surface;
use crate::sys::{Computer, LayeredPanel, UiaElement, WindowsScreens};
use crate::tone;

/// The space of the coordinates on Windows.
pub type Space = space::Physical;

/// Whether the highlight can be drawn here. UI Automation is part of Windows and needs no
/// permission, so it only fails on a system that is broken.
#[must_use]
pub fn capability() -> Capability {
    match Computer::open() {
        Ok(_) => Capability::Works,
        Err(error) => {
            tracing::warn!(%error, "in-place highlight: no UI Automation");
            Capability::Impossible(Reason::NoAccessibility)
        }
    }
}

/// Starts the highlight. `on_change` is called on its thread.
///
/// # Errors
///
/// UI Automation, the panel or a thread did not start. The app can go on without the highlight.
pub fn start(
    options: HighlightOptions,
    on_change: impl FnMut(InPlaceHighlight) + Send + 'static,
) -> io::Result<Highlight> {
    let appearance = Arc::default();
    let computer = Computer::open()?;
    let panel = LayeredPanel::open(Arc::clone(&appearance))?;
    Ok(Highlight {
        highlighter: Highlighter::start(panel, (), options, on_change)?,
        computer,
        appearance,
    })
}

/// The highlight, running. Dropping it closes the panel.
pub struct Highlight {
    highlighter: Highlighter<Space>,
    computer: Computer,
    /// Of the app the last selection was found in.
    appearance: Arc<Mutex<Option<Appearance>>>,
}

impl Highlight {
    /// Remembers a selection that is about to be read, and looks for it in the focused element of
    /// `process`, or of the app in front when the process is not known. To be called while the
    /// source app still has the focus. It returns at once.
    pub fn capture(&self, process: Option<u32>, text: &str) {
        if !self.highlighter.options().enabled {
            self.highlighter.capture_copy(text);
            return;
        }
        self.capture_with(text, move |computer, text| locate(computer, process, text));
    }

    /// Remembers a text that was read from a part of the screen, and looks for where that part is. It
    /// returns at once.
    pub fn capture_picture(&self, text: &str, picture: Arc<Picture>) {
        if !self.highlighter.options().enabled {
            self.highlighter.capture_copy(text);
            return;
        }
        // The text of a picture is not drawn again, so only the system says how dark it is.
        *self
            .appearance
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = None;
        let screens = Arc::new(WindowsScreens::default());
        self.highlighter.capture(text, move |text| {
            audie_inplace::picture::locate(&screens, text, &picture)
        });
    }

    /// `find` runs on another thread.
    pub(crate) fn capture_with(
        &self,
        text: &str,
        mut find: impl FnMut(&Computer, &str) -> Option<Located<UiaElement>> + Send + 'static,
    ) {
        let computer = self.computer.clone();
        let appearance = Arc::clone(&self.appearance);
        self.highlighter.capture(text, move |text| {
            let located = find(&computer, text);
            *appearance.lock().unwrap_or_else(PoisonError::into_inner) = located
                .as_ref()
                .map(|located| tone::appearance(&computer, located));
            let surface: Box<dyn TextSurface<Space>> =
                Box::new(Surface::new(computer.clone(), located?));
            Some(surface)
        });
    }

    pub fn reading(&self, event: ReadingEvent) {
        self.highlighter.reading(event);
    }

    /// Takes effect at the next segment. Turning the highlight off does at once.
    pub fn set_options(&self, options: HighlightOptions) {
        self.highlighter.set_options(options);
    }
}
