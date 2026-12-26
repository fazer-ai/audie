//! The X server (XWayland, on a Wayland session) and the window drawn on it.

use std::io;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use audie_inplace::gnome::xwayland_takes_windows;
use x11rb::connection::Connection;
use x11rb::image::{BitsPerPixel, Image, ImageOrder, ScanlinePad};
use x11rb::protocol::Event;
use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
use x11rb::protocol::xproto::{
    AtomEnum, ChangeWindowAttributesAux, ClipOrdering, Colormap, ColormapAlloc, ConnectionExt as _,
    CreateGCAux, CreateWindowAux, EventMask, Gcontext, PropMode, Rectangle, VisualClass, Visualid,
    Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use super::other;
use crate::panel::Canvas;
use crate::picture::{Area, Picture};

/// How long GNOME may take to manage a server that just started.
const MANAGED_LIMIT: Duration = Duration::from_secs(3);
const MANAGED_POLL: Duration = Duration::from_millis(20);

/// As many of them as are read from a property.
const MOST_WINDOWS: u32 = 4096;

/// One with an alpha channel.
const DEPTH: u8 = 32;

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        _NET_ACTIVE_WINDOW,
        _NET_CLIENT_LIST,
        _NET_SUPPORTING_WM_CHECK,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_NOTIFICATION,
    }
}

/// A server that a window can be opened on without harm.
pub(crate) struct Server {
    connection: RustConnection,
    root: Window,
    visual: Visualid,
    atoms: Atoms,
    /// Of the root window. It changes with the monitors.
    width: AtomicU32,
}

impl Server {
    /// Refuses a server that crashes and one that GNOME does not manage: XWayland can take the
    /// session down when a window is mapped before it is. Waits for up to a few seconds.
    pub(crate) fn connect() -> io::Result<Self> {
        let (connection, screen) = x11rb::connect(None).map_err(other)?;
        let atoms = Atoms::new(&connection)
            .map_err(other)?
            .reply()
            .map_err(other)?;
        if !xwayland_takes_windows(connection.setup().release_number) {
            return Err(refused("this XWayland crashes"));
        }
        let screen = &connection.setup().roots[screen];
        let root = screen.root;
        let visual = screen
            .allowed_depths
            .iter()
            .filter(|depth| depth.depth == DEPTH)
            .flat_map(|depth| &depth.visuals)
            .find(|visual| visual.class == VisualClass::TRUE_COLOR)
            .map(|visual| visual.visual_id)
            .ok_or_else(|| refused("no visual with alpha"))?;
        let width = AtomicU32::new(screen.width_in_pixels.into());
        let listen = ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY);
        connection
            .change_window_attributes(root, &listen)
            .map_err(other)?;
        let server = Self {
            connection,
            root,
            visual,
            atoms,
            width,
        };
        let until = Instant::now() + MANAGED_LIMIT;
        while server
            .windows_in(server.atoms._NET_SUPPORTING_WM_CHECK)?
            .is_empty()
        {
            if Instant::now() >= until {
                return Err(refused("no window manager"));
            }
            thread::sleep(MANAGED_POLL);
        }
        Ok(server)
    }

    pub(super) fn width(&self) -> f64 {
        // Errors of requests nobody waited for come here too. A window that closed is one.
        while let Ok(Some(event)) = self.connection.poll_for_event() {
            if let Event::ConfigureNotify(change) = event
                && change.window == self.root
            {
                self.width.store(change.width.into(), Ordering::Relaxed);
            }
        }
        self.width.load(Ordering::Relaxed).into()
    }

    /// `None` when the server does not say.
    pub(super) fn is_focused(&self) -> Option<bool> {
        let active = self.windows_in(self.atoms._NET_ACTIVE_WINDOW).ok()?;
        let of_apps = self.windows_in(self.atoms._NET_CLIENT_LIST).ok()?;
        Some(is_of_an_app(&active, &of_apps))
    }

    /// The windows a property of the root names.
    fn windows_in(&self, name: u32) -> io::Result<Vec<Window>> {
        let reply = self
            .connection
            .get_property(false, self.root, name, AtomEnum::WINDOW, 0, MOST_WINDOWS)
            .map_err(other)?
            .reply()
            .map_err(other)?;
        Ok(reply.value32().into_iter().flatten().collect())
    }

    /// Whether it still answers: XWayland can stop and start again.
    fn is_alive(&self) -> bool {
        self.connection
            .get_input_focus()
            .is_ok_and(|cookie| cookie.reply().is_ok())
    }
}

/// With a Wayland app in focus GNOME 46 names no active window, and GNOME 50 one of its own.
fn is_of_an_app(active: &[Window], of_apps: &[Window]) -> bool {
    active.iter().any(|window| of_apps.contains(window))
}

fn refused(why: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, why)
}

/// The one connection to the server, kept for as long as the highlight is on: XWayland stops when
/// nobody uses it, and each start is a chance of the crash.
#[derive(Clone, Default)]
pub(crate) struct SharedServer(Arc<Mutex<State>>);

#[derive(Default)]
enum State {
    #[default]
    NotAsked,
    Connected(Arc<Server>),
    /// Asking again would end the same way.
    Refused,
}

impl SharedServer {
    /// Connects when needed, which can take seconds.
    pub(crate) fn get(&self) -> Option<Arc<Server>> {
        let mut state = self.lock();
        if let State::Connected(server) = &*state
            && server.is_alive()
        {
            return Some(Arc::clone(server));
        }
        if matches!(*state, State::Refused) {
            return None;
        }
        match Server::connect() {
            Ok(server) => {
                let server = Arc::new(server);
                *state = State::Connected(Arc::clone(&server));
                Some(server)
            }
            Err(error) => {
                tracing::warn!(%error, "in-place highlight: no server to draw on, off until restart");
                *state = State::Refused;
                None
            }
        }
    }

    /// The server, when there is a connection to it.
    fn current(&self) -> Option<Arc<Server>> {
        match &*self.lock() {
            State::Connected(server) => Some(Arc::clone(server)),
            State::NotAsked | State::Refused => None,
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The canvas: a window that no click, no focus and no window manager reaches.
pub(crate) struct ClearWindow {
    servers: SharedServer,
    open: Option<OpenWindow>,
}

impl ClearWindow {
    pub(crate) fn new(servers: SharedServer) -> Self {
        Self {
            servers,
            open: None,
        }
    }
}

impl Canvas for ClearWindow {
    fn open(&mut self, area: Area) {
        self.open = None;
        let Some(server) = self.servers.current() else {
            return;
        };
        match OpenWindow::new(server, area) {
            Ok(window) => self.open = Some(window),
            Err(error) => tracing::debug!(%error, "in-place highlight: no window to draw on"),
        }
    }

    fn paint(&mut self, region: Area, picture: Option<&Picture>) {
        if let Some(window) = &self.open
            && let Err(error) = window.paint(region, picture)
        {
            tracing::debug!(%error, "in-place highlight: a frame was not drawn");
        }
    }

    fn close(&mut self) {
        self.open = None;
    }
}

struct OpenWindow {
    server: Arc<Server>,
    window: Window,
    colormap: Colormap,
    /// Paints nothing: its foreground is clear.
    clear: Gcontext,
}

impl OpenWindow {
    fn new(server: Arc<Server>, area: Area) -> io::Result<Self> {
        let c = &server.connection;
        let window = c.generate_id().map_err(other)?;
        let colormap = c.generate_id().map_err(other)?;
        let clear = c.generate_id().map_err(other)?;
        // From here on it is closed when something fails.
        let open = Self {
            server: Arc::clone(&server),
            window,
            colormap,
            clear,
        };
        c.create_colormap(ColormapAlloc::NONE, colormap, server.root, server.visual)
            .map_err(other)?;
        let look = CreateWindowAux::new()
            .override_redirect(1)
            .colormap(colormap)
            .border_pixel(0)
            .background_pixel(0);
        c.create_window(
            DEPTH,
            window,
            server.root,
            small(area.x),
            small(area.y),
            size(area.w),
            size(area.h),
            0,
            WindowClass::INPUT_OUTPUT,
            server.visual,
            &look,
        )
        .map_err(other)?;
        c.create_gc(clear, window, &CreateGCAux::new().foreground(0))
            .map_err(other)?;
        c.change_property32(
            PropMode::REPLACE,
            window,
            server.atoms._NET_WM_WINDOW_TYPE,
            AtomEnum::ATOM,
            &[server.atoms._NET_WM_WINDOW_TYPE_NOTIFICATION],
        )
        .map_err(other)?;
        // An empty shape for the input: every click goes through.
        c.shape_rectangles(
            SO::SET,
            SK::INPUT,
            ClipOrdering::UNSORTED,
            window,
            0,
            0,
            &[],
        )
        .map_err(other)?;
        c.map_window(window).map_err(other)?;
        c.flush().map_err(other)?;
        Ok(open)
    }

    /// The region is made whole out of sight and copied by one request, which the server does not
    /// show half done.
    fn paint(&self, region: Area, picture: Option<&Picture>) -> io::Result<()> {
        let c = &self.server.connection;
        let (w, h) = (size(region.w), size(region.h));
        let made = c.generate_id().map_err(other)?;
        c.create_pixmap(DEPTH, made, self.window, w, h)
            .map_err(other)?;
        let whole = Rectangle {
            x: 0,
            y: 0,
            width: w,
            height: h,
        };
        c.poly_fill_rectangle(made, self.clear, &[whole])
            .map_err(other)?;
        if let Some(picture) = picture {
            let image = Image::new(
                size(picture.area.w),
                size(picture.area.h),
                ScanlinePad::Pad32,
                DEPTH,
                BitsPerPixel::B32,
                ImageOrder::LsbFirst,
                (&picture.pixels[..]).into(),
            )
            .map_err(other)?;
            let (x, y) = (picture.area.x - region.x, picture.area.y - region.y);
            image
                .native(c.setup())
                .map_err(other)?
                .put(c, made, self.clear, small(x), small(y))
                .map_err(other)?;
        }
        let (x, y) = (small(region.x), small(region.y));
        c.copy_area(made, self.window, self.clear, 0, 0, x, y, w, h)
            .map_err(other)?;
        c.free_pixmap(made).map_err(other)?;
        c.flush().map_err(other)
    }
}

impl Drop for OpenWindow {
    fn drop(&mut self) {
        let c = &self.server.connection;
        let closed = c
            .free_gc(self.clear)
            .and_then(|_| c.destroy_window(self.window))
            .and_then(|_| c.free_colormap(self.colormap))
            .and_then(|_| c.flush());
        if closed.is_err() {
            tracing::debug!("in-place highlight: the server closed the window itself");
        }
    }
}

/// A place, in the 16 bits the protocol has for it.
fn small(value: i32) -> i16 {
    value.clamp(i16::MIN.into(), i16::MAX.into()) as i16
}

/// A size, which the protocol does not let be 0.
fn size(value: i32) -> u16 {
    value.clamp(1, i16::MAX.into()) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_of_the_shell_in_focus_is_no_x11_app() {
        let apps = [0x40_0003, 0x60_0001];
        assert!(is_of_an_app(&[0x60_0001], &apps));
        // GNOME 50 and GNOME 46, with a Wayland app in focus.
        assert!(!is_of_an_app(&[0x20_0003], &apps));
        assert!(!is_of_an_app(&[0], &apps));
        assert!(!is_of_an_app(&[], &apps));
    }
}
