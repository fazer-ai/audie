//! A connection to the X server: the one of the session, or XWayland.

use std::thread;
use std::time::{Duration, Instant};

use audie_platform::PlatformError;
use x11rb::connection::{Connection as _, RequestConnection as _};
use x11rb::errors::ReplyOrIdError;
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt as _, CreateWindowAux, EventMask, ImageFormat, WindowClass,
};
use x11rb::rust_connection::RustConnection;

use crate::host::Silence;
use crate::session::{Session, may_map_windows};

/// For GNOME to attach to an XWayland that has just started. A window before that can end both.
const MANAGER_TIME: Duration = Duration::from_secs(3);
const MANAGER_POLL: Duration = Duration::from_millis(50);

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

    pub(super) fn release(&self) -> u32 {
        self.connection.setup().release_number
    }

    /// For showing windows, which not every server takes: `Unsupported` where they are not to be
    /// shown. Can wait a few seconds for GNOME.
    pub(super) fn for_windows(session: Session) -> Result<Self, PlatformError> {
        let failed = |error: Failure| PlatformError::Failed {
            detail: format!("the X server: {error}"),
        };
        let server = Self::connect().map_err(failed)?;
        let release = server.release();
        if !may_map_windows(session, release) {
            tracing::warn!(release, "no window goes up on this XWayland");
            return Err(PlatformError::Unsupported);
        }
        if !has_manager(&server).map_err(failed)? {
            return Err(PlatformError::Unsupported);
        }
        Ok(server)
    }

    /// Four bytes for each point, to a picture of the server and how many bits each point has there.
    /// As many rows at a time as one request takes.
    pub(super) fn send_pixels(
        &self,
        pixels: &[u8],
        width: u16,
        (to, depth): (u32, u8),
        graphics: u32,
    ) -> Result<(), Failure> {
        let row = usize::from(width) * 4;
        let rows = (self.connection.maximum_request_bytes() / 2 / row).max(1);
        let mut y = 0_u16;
        for part in pixels.chunks(row * rows) {
            let height = u16::try_from(part.len() / row)?;
            self.connection.put_image(
                ImageFormat::Z_PIXMAP,
                to,
                graphics,
                width,
                height,
                0,
                i16::try_from(y)?,
                0,
                depth,
                part,
            )?;
            y += height;
        }
        Ok(())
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

fn has_manager(server: &Server) -> Result<bool, Failure> {
    let property = server.atom("_NET_SUPPORTING_WM_CHECK")?;
    let deadline = Instant::now() + MANAGER_TIME;
    loop {
        let reply = server
            .connection
            .get_property(false, server.root, property, AtomEnum::WINDOW, 0, 1)?
            .reply()?;
        if !reply.value.is_empty() {
            return Ok(true);
        }
        if Instant::now() >= deadline {
            return Ok(false);
        }
        thread::sleep(MANAGER_POLL);
    }
}
