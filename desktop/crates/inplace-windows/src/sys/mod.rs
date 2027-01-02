//! The calls to Windows, one kind per file. Nothing here decides anything.

mod canvas;
mod com;
mod letters;
mod panel;
mod screen;
#[cfg(test)]
mod tests;
mod uia;
mod windows;

use std::io;
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use audie_inplace::WindowState;
use audie_inplace::space::{Physical, Rect, Scale};

pub(crate) use panel::LayeredPanel;
pub(crate) use screen::WindowsScreens;
pub(crate) use uia::UiaElement;

use crate::face::Face;
use crate::host::{Answer, Desktop, Window};
use letters::Letters;
use uia::Automation;

/// This computer, asked from a thread of the multithreaded apartment. A clone is the same client of
/// UI Automation.
#[derive(Clone)]
pub(crate) struct Computer {
    automation: Automation,
}

impl Computer {
    /// Waits for UI Automation to load. Any thread can call it, one with windows of its own too.
    pub(crate) fn open() -> io::Result<Self> {
        // The first client of a process sets up the rest of UI Automation, and another one that is
        // made meanwhile fails.
        static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
        let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
        // A client belongs to the apartment of its thread, and that of the caller may be another.
        let automation = thread::Builder::new()
            .name("in-place-uia".into())
            .spawn(Automation::new)?
            .join()
            .map_err(|_| io::Error::other("UI Automation did not load"))??;
        Ok(Self { automation })
    }
}

impl Desktop for Computer {
    type Element = UiaElement;

    fn focused(&self) -> Answer<UiaElement> {
        self.automation.focused()
    }

    fn foreground(&self) -> Option<(Window, u32)> {
        windows::foreground()
    }

    fn window(&self, window: Window) -> WindowState<Physical> {
        screen::with_covers(window)
    }

    fn displays(&self) -> Vec<Rect<Physical>> {
        windows::displays()
    }

    fn scale(&self, window: Window) -> Scale {
        windows::scale(window)
    }

    fn line_height(&self, face: &Face, size: f64) -> Option<f64> {
        Letters::new().ok()?.line_height(face, size)
    }

    fn dark_window(&self, window: Window) -> Option<bool> {
        windows::dark(window)
    }

    fn dark_system(&self) -> bool {
        windows::dark_system()
    }

    fn now(&self) -> Instant {
        Instant::now()
    }

    fn sleep(&self, time: Duration) {
        thread::sleep(time);
    }
}
