//! The word highlight on Ubuntu with GNOME, on Wayland and on X11, with no extension of the Shell.
//!
//! Where a word is comes from three places, none of which knows it alone. The app says through
//! AT-SPI where the word is in its window, GNOME Shell says the same way where the window is and
//! what covers it, and [`audie_inplace::gnome`] says what the numbers of each mean. The marker is
//! drawn on an X11 window, through XWayland on a Wayland session, because Wayland gives an app no
//! way to put a window over another's.
//!
//! [`start`] gives a [`Highlight`]. The app tells it of each selection ([`Highlight::capture`]) and
//! of the reading, and is told when the text is highlighted. Nothing is changed in other apps nor
//! in the system. What the user has to turn on is in the answer of [`capability`].
//!
//! `host` is what this crate asks of the desktop, as traits, and `sys` the real calls. Everything
//! else decides, and is tested on any system.
#![cfg(any(target_os = "linux", test))]
#![cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "only the tests run on the other systems")
)]

mod capability;
mod host;
mod letters;
mod locate;
mod monitors;
mod panel;
mod picture;
mod selection;
mod shell;
mod surface;
#[cfg(target_os = "linux")]
mod sys;
#[cfg(test)]
mod tests;
mod toolkit;

#[cfg(target_os = "linux")]
pub use app::{Highlight, capability, start};

/// The coordinates this system works in.
pub type Space = audie_inplace::space::Stage;

#[cfg(target_os = "linux")]
mod app {
    use std::io;
    use std::sync::Arc;

    use audie_inplace::{
        Capability, HighlightOptions, Highlighter, InPlaceHighlight, ReadingEvent, TextSurface,
    };
    use audie_platform::picture::Picture;

    use super::Space;
    use crate::panel::panel;
    use crate::surface::AppText;
    use crate::sys::x11::{ClearWindow, SharedServer};
    use crate::sys::{self, Linux, SystemTheme};

    /// Whether the highlight can be drawn on this desktop. The answer changes when the user turns
    /// accessibility on. Asks several programs, and may start XWayland: it can take seconds, so it
    /// does not belong on the main thread.
    #[must_use]
    pub fn capability() -> Capability {
        sys::facts().capability()
    }

    /// The highlight, running. Dropping it closes its window.
    pub struct Highlight {
        highlighter: Highlighter<Space>,
        server: SharedServer,
    }

    /// Starts the highlight. Nothing is asked of the system before the first [`Highlight::capture`].
    /// `on_change` is called on the highlight's own thread.
    pub fn start(
        options: HighlightOptions,
        on_change: impl FnMut(InPlaceHighlight) + Send + 'static,
    ) -> io::Result<Highlight> {
        let server = SharedServer::default();
        let theme = SystemTheme::default();
        let (panel, upkeep) = panel(ClearWindow::new(server.clone()), move || theme.read());
        Ok(Highlight {
            highlighter: Highlighter::start(panel, upkeep, options, on_change)?,
            server,
        })
    }

    impl Highlight {
        /// Looks for `text`, which is selected and about to be read, in the app the user is in. Does
        /// not wait: that runs on a thread of its own. `process` is that app, when it is known, which
        /// on Wayland it may not be.
        pub fn capture(&self, process: Option<u32>, text: &str) {
            if !self.highlighter.options().enabled {
                self.highlighter.capture_copy(text);
                return;
            }
            let server = self.server.clone();
            self.highlighter.capture(text, move |text| {
                // Without one there is nothing to draw on, so no app is asked either.
                let server = server.get()?;
                let host = Linux::connect(server)
                    .inspect_err(|error| tracing::debug!(%error, "in-place highlight: no bus"))
                    .ok()?;
                let found = AppText::find(host, process, text)?;
                Some(Box::new(found) as Box<dyn TextSurface<Space>>)
            });
        }

        /// What finds text in a picture here does not say where its words are, so nothing marks them.
        pub fn capture_picture(&self, text: &str, _: Arc<Picture>) {
            self.highlighter.capture_copy(text);
        }

        pub fn reading(&self, event: ReadingEvent) {
            self.highlighter.reading(event);
        }

        /// Takes effect at the next segment. Turning the highlight off does at once.
        pub fn set_options(&self, options: HighlightOptions) {
            self.highlighter.set_options(options);
        }
    }
}
