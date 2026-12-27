//! A connection to the X server: the one of the session, or XWayland.

use x11rb::connection::Connection as _;
use x11rb::errors::ReplyOrIdError;
use x11rb::protocol::xproto::{ConnectionExt as _, CreateWindowAux, EventMask, WindowClass};
use x11rb::rust_connection::RustConnection;

use crate::host::Silence;

pub(super) type Failure = Box<dyn std::error::Error + Send + Sync>;

pub(super) struct Server {
    pub(super) connection: RustConnection,
    pub(super) root: u32,
}

impl Server {
    pub(super) fn connect() -> Result<Self, Failure> {
        let (connection, screen) = x11rb::connect(None)?;
        let root = connection
            .setup()
            .roots
            .get(screen)
            .ok_or("no screen")?
            .root;
        Ok(Self { connection, root })
    }

    /// A window that is never shown, to talk through.
    pub(super) fn hidden_window(&self) -> Result<u32, ReplyOrIdError> {
        let window = self.connection.generate_id()?;
        self.connection.create_window(
            0,
            window,
            self.root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            0,
            &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE),
        )?;
        Ok(window)
    }

    pub(super) fn atom(&self, name: &str) -> Result<u32, Failure> {
        let cookie = self.connection.intern_atom(false, name.as_bytes())?;
        Ok(cookie.reply()?.atom)
    }
}

pub(super) fn refused(error: impl Into<Failure>) -> Silence {
    tracing::debug!(error = %error.into(), "the X server refused");
    Silence::Refused
}
