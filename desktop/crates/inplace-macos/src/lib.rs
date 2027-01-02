//! `audie-inplace` for macOS: where the text of another app is, through accessibility, and the panel
//! that marks the word being read over it.
//!
//! [`start`] gives a [`Highlight`], which needs the main thread to run its loop: that is where the
//! panel is drawn. Dropping it hides the panel and turns off what was turned on in other apps, and
//! takes up to half a second. It has to be dropped before the app closes: a process that just exits
//! leaves Chromium apps in the slower mode.
//!
//! What decides is written against the traits in `host`, and the calls to the system are in `sys`.
#![cfg(target_os = "macos")]

mod font_guess;
mod host;
mod locate;
mod marker;
mod modes;
mod native;
mod panel;
mod sys;
#[cfg(test)]
mod tests;
mod view;
mod web;

use std::io;
use std::sync::Arc;

use audie_inplace::capability::Step;
use audie_inplace::space::AxPoints;
use audie_inplace::{Capability, HighlightOptions, Highlighter, InPlaceHighlight, ReadingEvent};
use audie_platform::picture::Picture;
use modes::{ModeUpkeep, Modes};
use panel::MacPanel;
use sys::{Mac, MacScreens};

/// How many times the picture of a text is looked for. What is not where it just was read from is
/// seldom there later, and macOS counts each look and tells the person.
const LOOKS: u32 = 4;

/// The space the highlight works in here.
pub type Space = AxPoints;

/// Whether the highlight can be drawn. From macOS 27.3 on the permission may cover only some apps,
/// and then it works in those: in the others the text is shown elsewhere.
#[must_use]
pub fn capability() -> Capability {
    if sys::trusted() {
        Capability::Works
    } else {
        Capability::NeedsUser(Step::AccessibilityPermission)
    }
}

/// Starts the highlight. `on_change` is called on a thread of its own.
///
/// # Errors
///
/// When the system does not give it a thread.
pub fn start(
    options: HighlightOptions,
    on_change: impl FnMut(InPlaceHighlight) + Send + 'static,
) -> io::Result<Highlight> {
    let modes = Arc::new(Modes::new(Mac));
    let upkeep = ModeUpkeep(Arc::clone(&modes));
    let highlighter = Highlighter::start(MacPanel::new(), upkeep, options, on_change)?;
    Ok(Highlight {
        highlighter: Arc::new(highlighter),
        modes,
    })
}

/// The highlight, running.
pub struct Highlight {
    highlighter: Arc<Highlighter<Space>>,
    modes: Arc<Modes<Mac>>,
}

impl Highlight {
    /// Remembers a selection that is about to be read aloud and looks for where it is, on another
    /// thread. `process` is the one it was read from, when that is known.
    pub fn capture(&self, process: Option<u32>, text: &str) {
        if !self.highlighter.options().enabled {
            // Nothing is asked of the other app, nor changed in it.
            self.highlighter.capture_copy(text);
            return;
        }
        let modes = Arc::clone(&self.modes);
        let highlighter = Arc::downgrade(&self.highlighter);
        self.highlighter.capture(text, move |text| {
            let found = locate::locate(&Mac, &modes, process, text);
            // A mode may be on now for a reading that never starts.
            if let Some(highlighter) = highlighter.upgrade() {
                highlighter.wake();
            }
            found
        });
    }

    /// Remembers a text that was read from a part of the screen and looks for where that part is, on
    /// another thread.
    pub fn capture_picture(&self, text: &str, picture: Arc<Picture>) {
        if !self.highlighter.options().enabled || !sys::can_look() {
            self.highlighter.capture_copy(text);
            return;
        }
        let screens = Arc::new(MacScreens::default());
        let mut looks = 0;
        self.highlighter.capture(text, move |text| {
            looks += 1;
            if looks > LOOKS {
                return None;
            }
            audie_inplace::picture::locate(&screens, text, &picture)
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
