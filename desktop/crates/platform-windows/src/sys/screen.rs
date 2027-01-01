//! The window the person draws an area on, over a picture of all the monitors.
//!
//! Windows only gives the area chosen in its own tool to an app that came in a package, and to the
//! others through the clipboard. This one is in memory, and nothing else sees it.
#![allow(unsafe_code, reason = "calls about windows and GDI")]

use std::thread;
use std::time::Duration;

use audie_platform::PlatformError;
use audie_platform::area::{Area, Drawing};
use windows::Win32::Foundation::{
    ERROR_CLASS_ALREADY_EXISTS, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, EndPaint, ExcludeClipRect, FrameRect, GetDC, GetStockObject, HBRUSH, HDC,
    InvalidateRect, PAINTSTRUCT, ReleaseDC, SRCCOPY, WHITE_BRUSH,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, ReleaseCapture, SetCapture, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetSystemMetrics, IDC_CROSS, LoadCursorW,
    MA_NOACTIVATE, PostMessageW, RegisterClassW, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_SHOWNOACTIVATE, SetTimer, ShowWindow, WM_APP,
    WM_CAPTURECHANGED, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{Error, PCWSTR, Result, w};

use super::bar::dpi::InPixels;
use super::bar::native::{dispatch, next_message};
use super::bar::surface::Surface;
use super::failed;
use crate::picture::Picture;

/// For the menu the person clicked to fade away, or it would be in the picture.
const MENU_FADES: Duration = Duration::from_millis(200);
/// How soon it notices Escape, and that nobody wants the picture any more, in milliseconds.
const LOOK: u32 = 30;

/// Another window took the pointer.
const POINTER_TAKEN: u32 = WM_APP;
/// The monitors are not the ones of the picture any more.
const MONITORS_CHANGED: u32 = WM_APP + 1;

const CLASS: PCWSTR = w!("audie-screen");

/// The part of the screen the person drew. `None` when they gave up, with Escape or the right button.
pub(crate) fn choose(
    is_cancelled: &dyn Fn() -> bool,
) -> std::result::Result<Option<Picture>, PlatformError> {
    let _pixels = InPixels::on_this_thread();
    thread::sleep(MENU_FADES);
    let screen = Screen::now();
    let bright = screen
        .picture()
        .map_err(|error| failed("no picture of the screen", &error))?;
    let chosen = Chooser::open(&screen, &bright)
        .map_err(|error| failed("no window to choose on", &error))?
        .run(is_cancelled);
    Ok(chosen.map(|area| cut(&bright, screen.size.0, area)))
}

/// All the monitors together. The corner is negative with one to the left of the main one.
struct Screen {
    corner: (i32, i32),
    size: (i32, i32),
}

impl Screen {
    fn now() -> Self {
        // SAFETY: it takes a number and gives another.
        let of = |metric| unsafe { GetSystemMetrics(metric) };
        Self {
            corner: (of(SM_XVIRTUALSCREEN), of(SM_YVIRTUALSCREEN)),
            size: (of(SM_CXVIRTUALSCREEN), of(SM_CYVIRTUALSCREEN)),
        }
    }

    fn picture(&self) -> Result<Surface> {
        let picture = Surface::new(self.size)?;
        // SAFETY: with no window, it is the whole screen.
        let screen = unsafe { GetDC(None) };
        // SAFETY: both contexts are alive, and the bitmap has the size asked for.
        let copied = unsafe {
            BitBlt(
                picture.context(),
                0,
                0,
                self.size.0,
                self.size.1,
                Some(screen),
                self.corner.0,
                self.corner.1,
                SRCCOPY,
            )
        };
        // What it returns is whether there was something to release.
        // SAFETY: it was taken above and is not used after this.
        let _released = unsafe { ReleaseDC(None, screen) };
        copied.map(|()| picture)
    }
}

struct Chooser<'a> {
    window: Window,
    bright: &'a Surface,
    /// What is around the area.
    dark: Surface,
    drawing: Drawing,
}

impl<'a> Chooser<'a> {
    fn open(screen: &Screen, bright: &'a Surface) -> Result<Self> {
        let mut dark = Surface::new(screen.size)?;
        for (dark, bright) in dark.pixels_mut().iter_mut().zip(bright.pixels()) {
            // Half of each color.
            *dark = (bright >> 1) & 0x007F_7F7F;
        }
        Ok(Self {
            window: Window::open(screen)?,
            bright,
            dark,
            drawing: Drawing::on(screen.size),
        })
    }

    fn run(mut self, is_cancelled: &dyn Fn() -> bool) -> Option<Area> {
        // Pressed before this, it was for something else.
        escaped();
        while let Some(message) = next_message() {
            let (x, y) = message.point();
            let point = (x as i32, y as i32);
            match message.kind {
                WM_TIMER if is_cancelled() || escaped() => return None,
                WM_RBUTTONUP | MONITORS_CHANGED => return None,
                WM_PAINT => self.paint(),
                WM_LBUTTONDOWN => {
                    self.window.capture_pointer();
                    self.change(|drawing| drawing.down(point));
                }
                WM_MOUSEMOVE => self.change(|drawing| drawing.moved(point)),
                WM_LBUTTONUP => {
                    if let Some(area) = self.change(|drawing| drawing.up(point)) {
                        return Some(area);
                    }
                    self.window.release_pointer();
                }
                POINTER_TAKEN => self.change(Drawing::lost),
                _ => dispatch(&message),
            }
        }
        None
    }

    /// Draws again only where it looks different.
    fn change<T>(&mut self, change: impl FnOnce(&mut Drawing) -> T) -> T {
        let before = self.drawing.area();
        let answer = change(&mut self.drawing);
        let after = self.drawing.area();
        if before != after {
            for area in [before, after].into_iter().flatten() {
                self.window.draw_again(framed(area));
            }
        }
        answer
    }

    fn paint(&self) {
        let mut paint = PAINTSTRUCT::default();
        // SAFETY: the window is alive, and the struct outlives the call.
        let context = unsafe { BeginPaint(self.window.0, &raw mut paint) };
        if let Some(area) = self.drawing.area() {
            copy(self.bright, inner(area), context);
            let frame = framed(area);
            // SAFETY: the brush is one of the system.
            let white = HBRUSH(unsafe { GetStockObject(WHITE_BRUSH) }.0);
            // It fails only with a context that is not one.
            // SAFETY: the context is the one of this paint, and the rectangle outlives the call.
            let _drawn = unsafe { FrameRect(context, &raw const frame, white) };
            // The rest goes around, so that nothing is drawn twice and flickers.
            // SAFETY: the context is the one of this paint.
            unsafe { ExcludeClipRect(context, frame.left, frame.top, frame.right, frame.bottom) };
        }
        copy(&self.dark, paint.rcPaint, context);
        // It never fails.
        // SAFETY: it pairs with the call above.
        let _ended = unsafe { EndPaint(self.window.0, &raw const paint) };
    }
}

fn copy(from: &Surface, area: RECT, to: HDC) {
    // SAFETY: both contexts are alive, and what is out of a bitmap is not copied.
    let copied = unsafe {
        BitBlt(
            to,
            area.left,
            area.top,
            area.right - area.left,
            area.bottom - area.top,
            Some(from.context()),
            area.left,
            area.top,
            SRCCOPY,
        )
    };
    if let Err(error) = copied {
        tracing::debug!(%error, "the screen was not drawn");
    }
}

fn inner(area: Area) -> RECT {
    RECT {
        left: area.left,
        top: area.top,
        right: area.left + area.width,
        bottom: area.top + area.height,
    }
}

/// With the line around it.
fn framed(area: Area) -> RECT {
    let RECT {
        left,
        top,
        right,
        bottom,
    } = inner(area);
    RECT {
        left: left - 1,
        top: top - 1,
        right: right + 1,
        bottom: bottom + 1,
    }
}

fn cut(picture: &Surface, row: i32, area: Area) -> Picture {
    let [row, left, top, width, height] =
        [row, area.left, area.top, area.width, area.height].map(|side| side as usize);
    let pixels = picture
        .pixels()
        .chunks_exact(row)
        .skip(top)
        .take(height)
        .flat_map(|row| &row[left..left + width])
        .copied()
        .collect();
    Picture {
        width,
        height,
        pixels,
    }
}

/// Whether Escape was pressed since the last time, also when another window has the keyboard.
fn escaped() -> bool {
    // SAFETY: it takes the number of a key.
    unsafe { GetAsyncKeyState(VK_ESCAPE.0.into()) != 0 }
}

/// Closes when dropped. Only for the thread that opened it.
struct Window(HWND);

impl Window {
    /// Over the others, and never the active one: the app that was in front stays there.
    fn open(screen: &Screen) -> Result<Self> {
        // SAFETY: with no name, it is the program itself, which stays loaded.
        let module = HINSTANCE::from(unsafe { GetModuleHandleW(None) }?);
        register(module)?;
        // SAFETY: the class is registered, and its procedure uses nothing of ours.
        let window = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                CLASS,
                PCWSTR::null(),
                WS_POPUP,
                screen.corner.0,
                screen.corner.1,
                screen.size.0,
                screen.size.1,
                None,
                None,
                Some(module),
                None,
            )
        }?;
        let window = Self(window);
        // SAFETY: the window is alive, and with no function the timer only sends a message.
        if unsafe { SetTimer(Some(window.0), 1, LOOK, None) } == 0 {
            return Err(Error::from_thread());
        }
        // What it returns is whether the window was visible.
        // SAFETY: the window is alive.
        let _was_visible = unsafe { ShowWindow(window.0, SW_SHOWNOACTIVATE) };
        Ok(window)
    }

    fn draw_again(&self, area: RECT) {
        // It fails only with a window that is not one.
        // SAFETY: the window is alive, and the rectangle outlives the call.
        let _asked = unsafe { InvalidateRect(Some(self.0), Some(&raw const area), false) };
    }

    fn capture_pointer(&self) {
        // What it returns is the window that had it.
        // SAFETY: the window is alive and of this thread.
        let _before = unsafe { SetCapture(self.0) };
    }

    #[allow(clippy::unused_self, reason = "the pair of `capture_pointer`")]
    fn release_pointer(&self) {
        // SAFETY: it takes nothing. It fails when the pointer was already released.
        drop(unsafe { ReleaseCapture() });
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: the window is of this thread and is not used after this.
        drop(unsafe { DestroyWindow(self.0) });
    }
}

fn register(module: HINSTANCE) -> Result<()> {
    // SAFETY: with no module, it is one of the pointers of the system.
    let cursor = unsafe { LoadCursorW(None, IDC_CROSS) }?;
    let class = WNDCLASSW {
        lpfnWndProc: Some(procedure),
        hInstance: module,
        hCursor: cursor,
        lpszClassName: CLASS,
        ..WNDCLASSW::default()
    };
    // SAFETY: the procedure and the name live as long as the program.
    let atom = unsafe { RegisterClassW(&raw const class) };
    let error = Error::from_thread();
    // The second time it is already there.
    if atom == 0 && error.code() != ERROR_CLASS_ALREADY_EXISTS.to_hresult() {
        return Err(error);
    }
    Ok(())
}

/// Only what Windows asks directly comes here. The rest goes through [`next_message`].
extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let tell = |message| {
        // SAFETY: the message carries nothing. A window that has closed is an error.
        drop(unsafe { PostMessageW(Some(window), message, WPARAM(0), LPARAM(0)) });
        LRESULT(0)
    };
    match message {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        // It covers all the monitors, whatever the scale of each.
        WM_DPICHANGED => LRESULT(0),
        WM_CAPTURECHANGED => tell(POINTER_TAKEN),
        WM_DISPLAYCHANGE => tell(MONITORS_CHANGED),
        // SAFETY: these are the arguments Windows gave.
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

#[cfg(test)]
mod tests {
    use super::super::station;
    use super::*;

    /// What is chosen with these messages, on the desktop of the tests.
    fn chosen(messages: &[(u32, (u16, u16))], is_cancelled: bool) -> Option<Area> {
        let _turn = station::enter();
        let _pixels = InPixels::on_this_thread();
        let screen = Screen::now();
        let bright = Surface::new(screen.size).unwrap();
        let chooser = Chooser::open(&screen, &bright).unwrap();
        for &(message, (x, y)) in messages {
            let point = u32::from(x) | u32::from(y) << 16;
            // SAFETY: the message carries only a point.
            unsafe {
                PostMessageW(
                    Some(chooser.window.0),
                    message,
                    WPARAM(0),
                    LPARAM(point as isize),
                )
            }
            .unwrap();
        }
        chooser.run(&|| is_cancelled)
    }

    #[test]
    fn what_is_drawn_after_a_click_is_chosen() {
        let click = [(WM_LBUTTONDOWN, (5, 5)), (WM_LBUTTONUP, (5, 5))];
        let drag = [
            (WM_LBUTTONDOWN, (90, 40)),
            (WM_MOUSEMOVE, (50, 30)),
            (WM_LBUTTONUP, (10, 20)),
        ];
        let area = Area {
            left: 10,
            top: 20,
            width: 80,
            height: 20,
        };
        assert_eq!(chosen(&[&click[..], &drag].concat(), false), Some(area));
    }

    #[test]
    fn the_right_button_and_a_stop_give_up() {
        let start = (WM_LBUTTONDOWN, (90, 40));
        assert_eq!(chosen(&[start, (WM_RBUTTONUP, (50, 30))], false), None);
        assert_eq!(chosen(&[start], true), None);
    }

    #[test]
    fn the_part_that_was_drawn_is_cut_out() {
        let mut whole = Surface::new((4, 3)).unwrap();
        for (at, pixel) in whole.pixels_mut().iter_mut().enumerate() {
            *pixel = at as u32;
        }
        let area = Area {
            left: 1,
            top: 1,
            width: 2,
            height: 2,
        };
        let picture = cut(&whole, 4, area);
        assert_eq!((picture.width, picture.height), (2, 2));
        assert_eq!(picture.pixels, [5, 6, 9, 10]);
    }
}
