//! The calls to the desktop, one kind per file. Nothing here decides anything.

mod bus;
mod gnome;
mod tree;
pub(crate) mod x11;

use std::io;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use zbus::blocking::Connection;

use crate::capability::Facts;
use crate::host::Desktop;
use crate::monitors::Monitors;
use crate::panel::Theme;
use x11::Server;

/// This desktop, as one lookup sees it: a connection to each bus and the X server.
pub(crate) struct Linux {
    session: Connection,
    accessibility: Connection,
    server: Arc<Server>,
}

impl Linux {
    pub(crate) fn connect(server: Arc<Server>) -> zbus::Result<Self> {
        let session = bus::session()?;
        Ok(Self {
            accessibility: bus::accessibility(&session)?,
            session,
            server,
        })
    }
}

impl Desktop for Linux {
    fn shell_version(&self) -> Option<u32> {
        gnome::shell_version(&self.session)
    }

    fn monitors(&self) -> Option<Monitors> {
        gnome::monitors(&self.session)
    }

    fn x11_width(&self) -> f64 {
        self.server.width()
    }

    fn x11_focused(&self) -> Option<bool> {
        self.server.is_focused()
    }

    fn now(&self) -> Instant {
        Instant::now()
    }
}

/// The colors of the system, from a connection made when they are first asked.
#[derive(Default)]
pub(crate) struct SystemTheme(OnceLock<Option<Connection>>);

impl SystemTheme {
    pub(crate) fn read(&self) -> Theme {
        self.0
            .get_or_init(|| bus::session().ok())
            .as_ref()
            .map(gnome::theme)
            .unwrap_or_default()
    }
}

/// What [`capability`](crate::capability) is decided from.
pub(crate) fn facts() -> Facts {
    let session = bus::session().ok();
    Facts {
        desktop: std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
        overlay: Server::connect().is_ok(),
        accessible: session
            .as_ref()
            .is_some_and(|session| bus::accessibility(session).is_ok()),
        support_on: session.as_ref().is_some_and(bus::support_on),
    }
}

fn other(error: impl std::error::Error + Send + Sync + 'static) -> io::Error {
    io::Error::other(error)
}
