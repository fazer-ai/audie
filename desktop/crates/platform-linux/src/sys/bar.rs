//! The window of the bar: a window of X11, through XWayland on Wayland.
//!
//! The window manager is told to leave it alone, so it goes where it is put, over the others, and
//! never takes the focus. A Wayland app cannot have such a window on GNOME.

use std::sync::Arc;

use audie_overlay::PointerEvent;
use audie_platform::PlatformError;
use x11rb::connection::Connection as _;
use x11rb::protocol::Event;
use x11rb::protocol::randr::{ConnectionExt as _, NotifyMask};
use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
use x11rb::protocol::xproto::{
    ChangeWindowAttributesAux, ClipOrdering, ColormapAlloc, ConfigureWindowAux, ConnectionExt as _,
    CreateGCAux, CreateWindowAux, EventMask, NotifyMode, Rectangle, StackMode, VisualClass,
    WindowClass,
};

use super::monitors;
use super::xserver::{Failure, Server};
use crate::bar::image::{Image, Strip};
use crate::bar::place::Screen;
use crate::session::Session;

const LEFT_BUTTON: u8 = 1;

pub(crate) struct Panel {
    server: Server,
    window: u32,
    graphics: u32,
}

impl Panel {
    /// Can wait a few seconds for GNOME.
    pub(crate) fn open(session: Session) -> Result<Arc<Self>, PlatformError> {
        let failed = |error: Failure| PlatformError::Failed {
            detail: format!("the window of the bar: {error}"),
        };
        let server = Server::for_windows(session)?;
        Self::create(server).map(Arc::new).map_err(failed)
    }

    fn create(server: Server) -> Result<Self, Failure> {
        let connection = &server.connection;
        let visual = visual_with_alpha(&server).ok_or("no window with transparency")?;
        let colors = connection.generate_id()?;
        connection.create_colormap(ColormapAlloc::NONE, colors, server.root, visual)?;
        let window = connection.generate_id()?;
        let events = EventMask::POINTER_MOTION
            | EventMask::LEAVE_WINDOW
            | EventMask::BUTTON_PRESS
            | EventMask::BUTTON_RELEASE
            | EventMask::STRUCTURE_NOTIFY;
        connection
            .create_window(
                32,
                window,
                server.root,
                0,
                0,
                1,
                1,
                0,
                WindowClass::INPUT_OUTPUT,
                visual,
                &CreateWindowAux::new()
                    .background_pixel(0)
                    .border_pixel(0)
                    .colormap(colors)
                    .override_redirect(1)
                    .event_mask(events),
            )?
            .check()?;
        connection.randr_select_input(window, NotifyMask::SCREEN_CHANGE)?;
        let graphics = connection.generate_id()?;
        connection.create_gc(graphics, window, &CreateGCAux::new())?;
        connection.flush()?;
        Ok(Self {
            server,
            window,
            graphics,
        })
    }

    pub(crate) fn screen(&self) -> Result<Screen, Failure> {
        monitors::main_screen(&self.server)
    }

    /// The server draws the picture itself whenever a part of the window has to be drawn, so there
    /// is nothing to answer when it asks.
    pub(crate) fn show(&self, image: &Image, (x, y): (i32, i32)) -> Result<(), Failure> {
        let connection = &self.server.connection;
        let picture = connection.generate_id()?;
        connection.create_pixmap(32, picture, self.window, image.width, image.height)?;
        self.server
            .send_pixels(&image.pixels, image.width, (picture, 32), self.graphics)?;
        connection.change_window_attributes(
            self.window,
            &ChangeWindowAttributesAux::new().background_pixmap(picture),
        )?;
        connection.free_pixmap(picture)?;
        let solid: Vec<Rectangle> = image.solid.iter().map(rectangle).collect();
        connection.shape_rectangles(
            SO::SET,
            SK::INPUT,
            ClipOrdering::UNSORTED,
            self.window,
            0,
            0,
            &solid,
        )?;
        connection.configure_window(
            self.window,
            &ConfigureWindowAux::new()
                .x(x)
                .y(y)
                .width(u32::from(image.width))
                .height(u32::from(image.height))
                .stack_mode(StackMode::ABOVE),
        )?;
        connection.clear_area(false, self.window, 0, 0, 0, 0)?;
        connection.map_window(self.window)?.check()?;
        Ok(())
    }

    pub(crate) fn hide(&self) -> Result<(), Failure> {
        self.server.connection.unmap_window(self.window)?.check()?;
        Ok(())
    }

    /// Ends [`Self::listen`].
    pub(crate) fn destroy(&self) -> Result<(), Failure> {
        self.server.connection.destroy_window(self.window)?;
        self.server.connection.flush()?;
        Ok(())
    }

    /// Tells what the pointer does, and when the screens change, until the window is gone.
    pub(crate) fn listen(
        &self,
        mut on_pointer: impl FnMut(PointerEvent),
        on_screens: impl Fn(),
    ) -> Result<(), Failure> {
        let place = |x: i16, y: i16| (f64::from(x), f64::from(y));
        loop {
            match self.server.connection.wait_for_event()? {
                Event::MotionNotify(event) => {
                    let (x, y) = place(event.event_x, event.event_y);
                    on_pointer(PointerEvent::Moved { x, y });
                }
                Event::ButtonPress(event) if event.detail == LEFT_BUTTON => {
                    let (x, y) = place(event.event_x, event.event_y);
                    on_pointer(PointerEvent::Pressed { x, y });
                }
                Event::ButtonRelease(event) if event.detail == LEFT_BUTTON => {
                    let (x, y) = place(event.event_x, event.event_y);
                    on_pointer(PointerEvent::Released { x, y });
                }
                // The others are of a button going down or up.
                Event::LeaveNotify(event) if event.mode == NotifyMode::NORMAL => {
                    on_pointer(PointerEvent::Left);
                }
                Event::RandrScreenChangeNotify(_) => on_screens(),
                Event::DestroyNotify(_) => return Ok(()),
                _ => {}
            }
        }
    }
}

fn rectangle(strip: &Strip) -> Rectangle {
    Rectangle {
        x: strip.x,
        y: strip.y,
        width: strip.width,
        height: strip.height,
    }
}

fn visual_with_alpha(server: &Server) -> Option<u32> {
    let screens = &server.connection.setup().roots;
    screens
        .iter()
        .find(|screen| screen.root == server.root)?
        .allowed_depths
        .iter()
        .find(|depth| depth.depth == 32)?
        .visuals
        .iter()
        .find(|visual| visual.class == VisualClass::TRUE_COLOR)
        .map(|visual| visual.visual_id)
}
