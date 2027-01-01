//! The window the person draws an area on, over a picture of all the monitors.
//!
//! It is one the window manager leaves alone, as the one of the bar, so that it covers everything.
//! Such a window never gets the keyboard, and Escape has to give up. So a second one goes with it,
//! too small to be seen, that asks for the keyboard as any window of an app.

use std::thread;
use std::time::{Duration, Instant};

use audie_platform::area::{Area, Drawing};
use x11rb::connection::Connection as _;
use x11rb::protocol::Event;
use x11rb::protocol::randr::{ConnectionExt as _, NotifyMask};
use x11rb::protocol::xproto::{
    AtomEnum, ChangeGCAux, ConfigureWindowAux, ConnectionExt as _, CreateGCAux, CreateWindowAux,
    EventMask, PropMode, Rectangle, StackMode, WindowClass,
};
use x11rb::wrapper::ConnectionExt as _;

use super::hands::Codes;
use super::xserver::{Failure, Server};
use crate::screen::Picture;
use crate::screen::pixels::{Stretch, around};

/// How soon it notices the pointer, and that nobody wants the picture any more.
const LOOK: Duration = Duration::from_millis(10);
/// For the server to say what time it is there.
const CLOCK_TIME: Duration = Duration::from_secs(1);

const LEFT_BUTTON: u8 = 1;
const RIGHT_BUTTON: u8 = 3;

const ESCAPE: u32 = 0xff1b;
/// The cross in the font of pointers that every server has.
const CROSS: u16 = 34;
/// Three bytes of color, in four.
const DEPTH: u8 = 24;

/// Closes when dropped, with the connection.
pub(super) struct Chooser {
    server: Server,
    window: u32,
    keyboard: u32,
    escape: Option<u8>,
    close: u32,
    graphics: u32,
    bright: u32,
    dark: u32,
    stretch: Stretch,
    drawing: Drawing,
}

impl Chooser {
    pub(super) fn open(server: Server, on: &Picture) -> Result<Self, Failure> {
        let connection = &server.connection;
        let screen = connection.get_geometry(server.root)?.reply()?;
        if screen.depth != DEPTH {
            return Err(format!("a screen with {} bits", screen.depth).into());
        }
        let size = (screen.width, screen.height);
        let stretch =
            Stretch::new(on, (size.0.into(), size.1.into())).ok_or("a picture with no size")?;
        let graphics = connection.generate_id()?;
        connection.create_gc(graphics, server.root, &CreateGCAux::new())?;
        let (bright, dark) = stretch.pixels(on);
        let bright = pixmap(&server, &bright, size, graphics)?;
        let dark = pixmap(&server, &dark, size, graphics)?;
        let window = connection.generate_id()?;
        connection
            .create_window(
                x11rb::COPY_DEPTH_FROM_PARENT,
                window,
                server.root,
                0,
                0,
                size.0,
                size.1,
                0,
                WindowClass::INPUT_OUTPUT,
                x11rb::COPY_FROM_PARENT,
                // The server draws the dark one by itself.
                &CreateWindowAux::new()
                    .background_pixmap(dark)
                    .override_redirect(1)
                    .cursor(cross(&server)?)
                    .event_mask(
                        EventMask::BUTTON_PRESS
                            | EventMask::BUTTON_RELEASE
                            | EventMask::POINTER_MOTION
                            | EventMask::EXPOSURE,
                    ),
            )?
            .check()?;
        connection.randr_select_input(window, NotifyMask::SCREEN_CHANGE)?;
        connection.map_window(window)?.check()?;
        let close = server.atom("WM_DELETE_WINDOW")?;
        let keyboard = keyboard(&server, close)?;
        connection.configure_window(
            window,
            &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
        )?;
        connection.flush()?;
        Ok(Self {
            escape: Codes::of(&server)?.find(ESCAPE),
            window,
            keyboard,
            close,
            graphics,
            bright,
            dark,
            stretch,
            drawing: Drawing::on((size.0.into(), size.1.into())),
            server,
        })
    }

    /// The part of the picture the person drew. `None` when they gave up, with Escape or the right
    /// button.
    pub(super) fn run(mut self, is_cancelled: &dyn Fn() -> bool) -> Result<Option<Area>, Failure> {
        let mut drawn = None;
        while !is_cancelled() {
            while let Some(event) = self.server.connection.poll_for_event()? {
                let point = |x: i16, y: i16| (i32::from(x), i32::from(y));
                match event {
                    Event::ButtonPress(event) if event.detail == LEFT_BUTTON => {
                        self.drawing.down(point(event.event_x, event.event_y));
                    }
                    Event::MotionNotify(event) => {
                        self.drawing.moved(point(event.event_x, event.event_y));
                    }
                    Event::ButtonRelease(event) if event.detail == LEFT_BUTTON => {
                        if let Some(area) = self.drawing.up(point(event.event_x, event.event_y)) {
                            return Ok(self.stretch.on_picture(area));
                        }
                    }
                    // Up and not down, or the app under the window would get the other half.
                    Event::ButtonRelease(event) if event.detail == RIGHT_BUTTON => return Ok(None),
                    Event::KeyPress(event) if Some(event.detail) == self.escape => return Ok(None),
                    Event::ClientMessage(event)
                        if event.window == self.keyboard
                            && event.data.as_data32().first() == Some(&self.close) =>
                    {
                        return Ok(None);
                    }
                    // The monitors are not the ones of the picture any more.
                    Event::RandrScreenChangeNotify(_) => return Ok(None),
                    Event::Expose(_) => self.draw(None)?,
                    Event::Error(error) => return Err(format!("{error:?}").into()),
                    _ => {}
                }
            }
            if self.drawing.area() != drawn {
                self.draw(drawn)?;
                drawn = self.drawing.area();
            }
            thread::sleep(LOOK);
        }
        Ok(None)
    }

    /// The area as it is now, in the place of the one from before.
    fn draw(&self, before: Option<Area>) -> Result<(), Failure> {
        let connection = &self.server.connection;
        let now = self.drawing.area();
        if let Some(before) = before {
            for part in around(framed(before), now.map(framed)) {
                self.copy(self.dark, part)?;
            }
        }
        if let Some(area) = now {
            self.copy(self.bright, area)?;
            let white = connection
                .setup()
                .roots
                .first()
                .ok_or("no screen")?
                .white_pixel;
            connection.change_gc(self.graphics, &ChangeGCAux::new().foreground(white))?;
            let frame = framed(area);
            let frame = Rectangle {
                x: i16::try_from(frame.left)?,
                y: i16::try_from(frame.top)?,
                // The line goes one point beyond what is said.
                width: u16::try_from(frame.width - 1)?,
                height: u16::try_from(frame.height - 1)?,
            };
            connection.poly_rectangle(self.window, self.graphics, &[frame])?;
        }
        connection.flush()?;
        Ok(())
    }

    fn copy(&self, from: u32, area: Area) -> Result<(), Failure> {
        let (left, top) = (area.left.max(0), area.top.max(0));
        let width = area.left + area.width - left;
        let height = area.top + area.height - top;
        // No size means all of it to some requests.
        if width <= 0 || height <= 0 {
            return Ok(());
        }
        let (x, y) = (i16::try_from(left)?, i16::try_from(top)?);
        self.server.connection.copy_area(
            from,
            self.window,
            self.graphics,
            x,
            y,
            x,
            y,
            u16::try_from(width)?,
            u16::try_from(height)?,
        )?;
        Ok(())
    }
}

/// With the line around it.
fn framed(area: Area) -> Area {
    Area {
        left: area.left - 1,
        top: area.top - 1,
        width: area.width + 2,
        height: area.height + 2,
    }
}

fn pixmap(
    server: &Server,
    pixels: &[u8],
    (width, height): (u16, u16),
    graphics: u32,
) -> Result<u32, Failure> {
    let pixmap = server.connection.generate_id()?;
    server
        .connection
        .create_pixmap(DEPTH, pixmap, server.root, width, height)?
        .check()?;
    server.send_pixels(pixels, width, (pixmap, DEPTH), graphics)?;
    Ok(pixmap)
}

fn cross(server: &Server) -> Result<u32, Failure> {
    let connection = &server.connection;
    let font = connection.generate_id()?;
    connection.open_font(font, b"cursor")?;
    let cursor = connection.generate_id()?;
    connection
        .create_glyph_cursor(
            cursor,
            font,
            font,
            CROSS,
            // Its edge.
            CROSS + 1,
            0,
            0,
            0,
            u16::MAX,
            u16::MAX,
            u16::MAX,
        )?
        .check()?;
    Ok(cursor)
}

/// The window that gets the keys.
fn keyboard(server: &Server, close: u32) -> Result<u32, Failure> {
    let connection = &server.connection;
    let window = connection.generate_id()?;
    connection
        .create_window(
            x11rb::COPY_DEPTH_FROM_PARENT,
            window,
            server.root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_OUTPUT,
            x11rb::COPY_FROM_PARENT,
            &CreateWindowAux::new()
                .background_pixel(0)
                .event_mask(EventMask::KEY_PRESS | EventMask::PROPERTY_CHANGE),
        )?
        .check()?;
    let atoms = |property: &str, values: &[u32]| -> Result<(), Failure> {
        let property = server.atom(property)?;
        connection.change_property32(
            PropMode::REPLACE,
            window,
            property,
            AtomEnum::ATOM,
            values,
        )?;
        Ok(())
    };
    atoms("WM_PROTOCOLS", &[close])?;
    atoms(
        "_NET_WM_STATE",
        &[
            server.atom("_NET_WM_STATE_SKIP_TASKBAR")?,
            server.atom("_NET_WM_STATE_SKIP_PAGER")?,
        ],
    )?;
    // No title bar: the second number says that the third one counts, and the third is none.
    let hints = server.atom("_MOTIF_WM_HINTS")?;
    connection.change_property32(PropMode::REPLACE, window, hints, hints, &[2, 0, 0, 0, 0])?;
    connection.change_property8(
        PropMode::REPLACE,
        window,
        AtomEnum::WM_CLASS,
        AtomEnum::STRING,
        b"audie\0audie\0",
    )?;
    // GNOME gives the keyboard to a new window only when the person did something as recent.
    let now = now(server, window)?;
    let used = server.atom("_NET_WM_USER_TIME")?;
    connection.change_property32(PropMode::REPLACE, window, used, AtomEnum::CARDINAL, &[now])?;
    connection.map_window(window)?.check()?;
    Ok(window)
}

/// The time of the server, which it only says with an event.
fn now(server: &Server, window: u32) -> Result<u32, Failure> {
    let connection = &server.connection;
    connection.change_property8(
        PropMode::APPEND,
        window,
        AtomEnum::WM_NAME,
        AtomEnum::STRING,
        b"audie",
    )?;
    connection.flush()?;
    let deadline = Instant::now() + CLOCK_TIME;
    while Instant::now() < deadline {
        match connection.poll_for_event()? {
            Some(Event::PropertyNotify(event)) => return Ok(event.time),
            Some(_) => {}
            None => thread::sleep(Duration::from_millis(1)),
        }
    }
    Err("the X server did not say the time".into())
}
