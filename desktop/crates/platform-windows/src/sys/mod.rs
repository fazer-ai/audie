//! The calls to Windows, one kind per file. Nothing here decides anything.

mod automation;
pub(crate) mod bar;
mod clipboard;
mod com;
mod keyboard;
mod memory;
pub(crate) mod menu;
pub(crate) mod package;
pub(crate) mod picture;
pub(crate) mod privacy;
mod process;
pub(crate) mod screen;
pub(crate) mod settings;
#[cfg(test)]
mod station;
mod uia;
mod window;

use std::thread;
use std::time::{Duration, Instant};

use audie_platform::{PlatformError, Surroundings};
use audie_user_text::UserText;

use crate::focus::{self, Selected};
use crate::host::{
    Board, BoardError, Clock, Contents, Desktop, Focus, Integrity, Keyboard, NotPosted, Seen,
    Silence, State, Stroke, Window,
};
use automation::Automation;

/// This computer.
#[derive(Default)]
pub(crate) struct Windows {
    automation: Automation,
}

impl Desktop for Windows {
    fn front_window(&self) -> Option<Window> {
        window::front()
    }

    fn integrity(&self, process: u32) -> Integrity {
        process::integrity(process)
    }

    fn own_integrity(&self) -> Option<u32> {
        process::own_integrity()
    }

    fn program(&self, process: u32) -> Option<String> {
        process::program(process)
    }
}

impl Focus for Windows {
    fn selection(&self) -> Selected {
        self.automation
            .ask(focus::selection)
            .unwrap_or(Selected::Silent(Silence::TimedOut))
    }

    fn is_protected(&self) -> bool {
        self.automation.ask(focus::is_protected).unwrap_or(false)
    }

    fn surroundings(&self) -> Option<Surroundings> {
        self.automation.ask(focus::surroundings).flatten()
    }
}

impl Keyboard for Windows {
    fn modifiers_held(&self) -> Vec<u16> {
        keyboard::modifiers_held()
    }

    fn post(&self, strokes: &[Stroke]) -> Result<(), NotPosted> {
        keyboard::post(strokes)
    }
}

impl Board for Windows {
    fn sequence(&self) -> u32 {
        clipboard::sequence()
    }

    fn contents(&self) -> Result<Seen<Contents>, BoardError> {
        clipboard::contents()
    }

    fn text(&self) -> Result<Seen<Option<UserText>>, BoardError> {
        clipboard::text()
    }

    fn replace(&self, contents: &Contents, state: State) -> Result<Option<State>, BoardError> {
        clipboard::replace(contents, state)
    }
}

impl Clock for Windows {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn sleep(&self, time: Duration) {
        thread::sleep(time);
    }
}

/// `action` is a constant of ours. The error of Windows says only what went wrong, never with what.
pub(crate) fn failed(action: &str, error: &windows::core::Error) -> PlatformError {
    PlatformError::Failed {
        detail: format!("{action}: {error}"),
    }
}
