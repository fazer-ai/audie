//! Reading a part of the screen, on this desktop.

use std::thread;
use std::time::{Duration, Instant};

use audie_platform::PlatformError;
use audie_platform::area::Area;

use super::chooser::Chooser;
use super::hands::held;
use super::screenshot::{self, Shot, shoot};
use super::shell;
use super::xserver::Server;
use crate::screen::shot::take;
use crate::screen::{Picture, Screen};
use crate::session::{Session, may_map_windows};

/// For the menu the person clicked to fade away, or it would be in the picture.
const MENU_FADES: Duration = Duration::from_millis(300);

/// The longest wait for the keys of the shortcut to come up.
const RELEASE_TIME: Duration = Duration::from_secs(1);
const RELEASE_POLL: Duration = Duration::from_millis(10);

pub(crate) struct UbuntuScreen {
    app_id: String,
    session: Session,
}

impl UbuntuScreen {
    pub(crate) fn new(app_id: String, session: Session) -> Self {
        Self { app_id, session }
    }
}

/// Whether GNOME gives pictures of the screen, and the window to choose on can be shown.
pub(crate) fn works(session: Session) -> bool {
    let gnome = shell::gnome();
    gnome.version.is_some()
        && gnome.has_screenshot_portal
        && Server::connect().is_ok_and(|server| may_map_windows(session, server.release()))
}

pub(crate) fn refusal(app_id: &str) -> Option<PlatformError> {
    screenshot::refusal(app_id)
}

pub(crate) fn ask_again(app_id: &str) -> Result<(), PlatformError> {
    screenshot::ask_again(app_id)
}

impl Screen for UbuntuScreen {
    fn picture(&self, is_cancelled: &dyn Fn() -> bool) -> Result<Option<Picture>, PlatformError> {
        // On Wayland nobody says which keys are down.
        let deadline = Instant::now() + RELEASE_TIME;
        while self.session == Session::X11 && held().unwrap_or(false) && Instant::now() < deadline {
            thread::sleep(RELEASE_POLL);
        }
        thread::sleep(MENU_FADES);
        let (file, is_wanted) = match shoot(&self.app_id, is_cancelled)? {
            Shot::File(file) => (file, true),
            Shot::Late(file) => (file, false),
            Shot::GivenUp => return Ok(None),
        };
        let picture = take(&file).map_err(|error| PlatformError::Failed {
            detail: format!("the file of the screen: {error}"),
        })?;
        Ok(is_wanted.then_some(picture))
    }

    fn choose(
        &self,
        on: &Picture,
        is_cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<Area>, PlatformError> {
        let server = Server::for_windows(self.session)?;
        Chooser::open(server, on)
            .and_then(|chooser| chooser.run(is_cancelled))
            .map_err(|error| PlatformError::Failed {
                detail: format!("the window to choose on: {error}"),
            })
    }
}
