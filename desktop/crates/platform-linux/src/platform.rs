use std::env;
use std::sync::Arc;
use std::thread;

use audie_platform::{
    PlatformError, ScreenReader, Selection, SelectionReader, SendKey, Surroundings, TextInserter,
};
use audie_user_text::UserText;

use crate::clipboard::Clipboard;
use crate::consent::ConsentStore;
use crate::permissions::LinuxPermissions;
use crate::screen::{FindLines, Reader};
use crate::session::Session;
use crate::sys::screen::UbuntuScreen;
use crate::sys::{Hands, Portal, Ubuntu};
use crate::{focus, insertion, selection};

#[must_use]
pub fn current_session() -> Session {
    let text = |name| env::var(name).ok();
    Session::of(
        text("XDG_SESSION_TYPE").as_deref(),
        text("WAYLAND_DISPLAY").as_deref(),
    )
}

/// Whether a part of the screen can be read here: only on GNOME, with its portal, and where a window
/// over the others can be shown. Asks other programs, so it does not belong on the main thread.
#[must_use]
pub fn reads_screen() -> bool {
    crate::sys::screen::works(current_session())
}

/// Whether the person refused the pictures of the screen, which GNOME keeps for good: a
/// [`PlatformError::ScreenRefused`]. Not for the main thread either.
#[must_use]
pub fn screen_refusal(app_id: &str) -> Option<PlatformError> {
    crate::sys::screen::refusal(app_id)
}

/// Forgets that refusal, so that the next picture asks again. Where it is shared, the other apps ask
/// again too, so only for a button that says it.
///
/// # Errors
///
/// [`PlatformError::Failed`] when GNOME does not take it.
pub fn ask_about_screen_again(app_id: &str) -> Result<(), PlatformError> {
    crate::sys::screen::ask_again(app_id)
}

/// Reading and typing in other apps. One for the whole app: two would not know about each other's
/// use of the clipboard.
pub struct LinuxPlatform {
    desktop: Arc<Desktop>,
    permissions: LinuxPermissions,
}

struct Desktop {
    ubuntu: Ubuntu,
    clipboard: Clipboard,
}

impl LinuxPlatform {
    /// Connects to nothing yet. `app_id` has to be the name of the app's `.desktop` file, which is
    /// how GNOME knows whose question it shows.
    #[must_use]
    pub fn new(app_id: &str, consent: Arc<dyn ConsentStore>) -> Self {
        let (hands, portal) = match current_session() {
            Session::X11 => (Hands::XTest, None),
            Session::Wayland => {
                let portal = Arc::new(Portal::new(app_id.to_owned(), consent));
                (Hands::through(Arc::clone(&portal)), Some(portal))
            }
        };
        Self {
            desktop: Arc::new(Desktop {
                ubuntu: Ubuntu::new(hands),
                clipboard: Clipboard::default(),
            }),
            permissions: LinuxPermissions { portal },
        }
    }

    #[must_use]
    pub fn selection_reader(&self) -> LinuxSelectionReader {
        LinuxSelectionReader {
            desktop: Arc::clone(&self.desktop),
        }
    }

    #[must_use]
    pub fn text_inserter(&self) -> LinuxTextInserter {
        LinuxTextInserter {
            desktop: Arc::clone(&self.desktop),
        }
    }

    #[must_use]
    pub fn permissions(&self) -> LinuxPermissions {
        self.permissions.clone()
    }

    /// Gives the clipboard back if a paste still holds it, which takes up to a second and a
    /// half. To be called
    /// before the app closes: the person would find the dictation where their copy was.
    pub fn close(&self) {
        self.desktop.clipboard.close(&self.desktop.ubuntu);
    }
}

impl Desktop {
    fn settle(&self) {
        self.clipboard.settle(&self.ubuntu);
    }
}

/// Reads the primary selection, checked against what the field in focus says. Never copies. Blocks
/// for two or three seconds with an app that hangs, so it does not belong on the main thread.
pub struct LinuxSelectionReader {
    desktop: Arc<Desktop>,
}

impl SelectionReader for LinuxSelectionReader {
    fn read(&mut self) -> Result<Selection, PlatformError> {
        selection::read(&self.desktop.ubuntu)
    }
}

/// Reads a part of the screen that the person draws around. Blocks while they choose, so it does not
/// belong on the main thread.
pub struct LinuxScreenReader(Reader<UbuntuScreen>);

impl LinuxScreenReader {
    /// `app_id` is the one of [`LinuxPlatform::new`].
    #[must_use]
    pub fn new(app_id: &str, find: FindLines) -> Self {
        let screen = UbuntuScreen::new(app_id.to_owned(), current_session());
        Self(Reader::new(screen, find))
    }
}

impl ScreenReader for LinuxScreenReader {
    fn read(
        &mut self,
        is_cancelled: &dyn Fn() -> bool,
        on_chosen: &dyn Fn(),
    ) -> Result<Option<Selection>, PlatformError> {
        self.0.read(is_cancelled, on_chosen)
    }
}

/// Pastes. The clipboard comes back a second later, in the background. Not for the main thread.
///
/// On Wayland it is `NotAllowed` until the person answers the question that
/// [`LinuxPermissions`] puts up: inserting never puts it up by itself.
pub struct LinuxTextInserter {
    desktop: Arc<Desktop>,
}

impl TextInserter for LinuxTextInserter {
    fn insert(&mut self, text: &UserText, then: Option<SendKey>) -> Result<(), PlatformError> {
        insertion::insert(&self.desktop.ubuntu, &self.desktop.clipboard, text, then)?;
        let desktop = Arc::clone(&self.desktop);
        let restore = thread::Builder::new()
            .name("audie-clipboard".to_owned())
            .spawn(move || desktop.settle());
        if restore.is_err() {
            self.desktop.settle();
        }
        Ok(())
    }

    fn surroundings(&mut self) -> Option<Surroundings> {
        focus::surroundings(&self.desktop.ubuntu)
    }
}
