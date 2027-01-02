//! What is on the screen, for a text that was read from a picture of it.
#![allow(unsafe_code, reason = "windows and pixels are asked by handle")]

use audie_inplace::picture::{Display, Pixels, Screens};
use audie_inplace::space::{Physical, Rect};
use audie_inplace::{WindowRef, WindowState};
use windows::Win32::Foundation::{HWND, LPARAM, POINT};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{BitBlt, GetDC, ReleaseDC, SRCCOPY};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GA_ROOT, GWL_EXSTYLE, GetAncestor, GetLayeredWindowAttributes, GetWindowLongPtrW,
    GetWindowThreadProcessId, LAYERED_WINDOW_ATTRIBUTES_FLAGS, LWA_ALPHA, LWA_COLORKEY,
    WS_EX_LAYERED, WS_EX_TRANSPARENT, WindowFromPoint,
};
use windows::core::{BOOL, Result};

use super::canvas::Bitmap;
use super::windows::{PhysicalPixels, displays, scale_at, state};
use crate::host::{LastSource, Look, Shown, Source, Window, covers, in_sight};

/// A layered window with at least this much of its own color hides what is behind it.
const OPAQUE: u8 = 128;

#[derive(Default)]
pub(crate) struct WindowsScreens {
    last: LastSource,
}

impl Screens<Physical> for WindowsScreens {
    fn displays(&self) -> Vec<Display<Physical>> {
        let displays = displays().into_iter().map(|frame| Display {
            frame,
            pixels: 1.0,
            scale: scale_at(&frame),
        });
        displays.collect()
    }

    fn pixels(&self, _: &Display<Physical>, area: Rect<Physical>) -> Option<Pixels> {
        // The mark is on the screen too. Where it was before and where it is after are both left out,
        // since it may move in the meantime.
        let mut ours = of_this_app();
        // SAFETY: it takes nothing. What was asked of the screen before this is on it after.
        if let Err(error) = unsafe { DwmFlush() } {
            tracing::debug!(%error, "in-place highlight: the screen may be late");
        }
        let taken = take(&area);
        ours.extend(of_this_app());
        let mut pixels = taken
            .inspect_err(|error| tracing::debug!(%error, "in-place highlight: no pixels"))
            .ok()?;
        for window in ours {
            pixels.hide(&window.inside(&area));
        }
        Some(pixels)
    }

    fn window_on(&self, area: &Rect<Physical>) -> Option<WindowRef> {
        let window = shown(None)
            .into_iter()
            .find(|(window, frame)| !is_ours(*window) && frame.intersects(area));
        window.map(|(window, _)| WindowRef::new(self.last.of(window)))
    }

    fn window_state(&self, window: &WindowRef) -> WindowState<Physical> {
        match window.get::<Source>() {
            Some(source) => {
                let state = state(source.window);
                WindowState {
                    onscreen: state.onscreen && !source.refused(),
                    ..state
                }
            }
            None => WindowState {
                frame: None,
                onscreen: false,
                occluders: Vec::new(),
            },
        }
    }
}

fn take(area: &Rect<Physical>) -> Result<Pixels> {
    let _pixels = PhysicalPixels::enter();
    let bitmap = Bitmap::new(area.w as i32, area.h as i32)?;
    // SAFETY: with no window, it is the whole screen.
    let screen = unsafe { GetDC(None) };
    // SAFETY: both devices are alive, and the bitmap has the size asked for.
    let copied = unsafe {
        BitBlt(
            bitmap.device(),
            0,
            0,
            area.w as i32,
            area.h as i32,
            Some(screen),
            area.x as i32,
            area.y as i32,
            SRCCOPY,
        )
    };
    // What it returns is whether there was something to release.
    // SAFETY: it was taken above and is not used after this.
    let _released = unsafe { ReleaseDC(None, screen) };
    copied?;
    let bytes = bitmap.pixels().iter();
    Ok(Pixels {
        width: area.w as usize,
        height: area.h as usize,
        // GDI leaves the transparency at zero.
        bytes: bytes
            .flat_map(|&[blue, green, red, _]| [red, green, blue, u8::MAX])
            .collect(),
    })
}

fn of_this_app() -> Vec<Rect<Physical>> {
    in_sight(&described(shown(None)))
}

/// Where a window is and what covers it.
pub(super) fn with_covers(window: Window) -> WindowState<Physical> {
    let state = state(window);
    let Some(frame) = state.frame.filter(|_| state.onscreen) else {
        return state;
    };
    WindowState {
        occluders: covers(&described(shown(Some(window))), &frame, hit),
        ..state
    }
}

fn described(windows: Vec<(Window, Rect<Physical>)>) -> Vec<Shown> {
    let windows = windows.into_iter().map(|(window, frame)| Shown {
        window,
        frame,
        is_ours: is_ours(window),
        look: look(window),
    });
    windows.collect()
}

/// One that lets the screen or the mouse through may be all over the screen, with nothing in it.
pub(super) fn look(window: Window) -> Look {
    // SAFETY: a window that is gone is an answer of zero.
    let style = unsafe { GetWindowLongPtrW(window.handle(), GWL_EXSTYLE) };
    let has = |flag: u32| style & flag as isize != 0;
    if has(WS_EX_TRANSPARENT.0) {
        return Look::Clear;
    }
    if !has(WS_EX_LAYERED.0) {
        return Look::Opaque;
    }
    let (mut alpha, mut flags) = (0, LAYERED_WINDOW_ATTRIBUTES_FLAGS::default());
    // SAFETY: the pointers are to values of ours.
    let asked = unsafe {
        GetLayeredWindowAttributes(
            window.handle(),
            None,
            Some(&raw mut alpha),
            Some(&raw mut flags),
        )
    };
    // It fails for a window that gives its own pixels, each with an alpha.
    if asked.is_err() {
        return Look::Unknown;
    }
    if flags.contains(LWA_ALPHA) && alpha < OPAQUE {
        Look::Clear
    } else if flags.contains(LWA_COLORKEY) {
        Look::Unknown
    } else {
        Look::Opaque
    }
}

/// The window that a click there goes to. Windows asks only the windows of this thread, which has
/// none, so no app is waited for.
fn hit(x: f64, y: f64) -> Option<Window> {
    let _pixels = PhysicalPixels::enter();
    let at = POINT {
        x: x as i32,
        y: y as i32,
    };
    // SAFETY: it takes only numbers.
    let part = unsafe { WindowFromPoint(at) };
    // SAFETY: a window that is gone by now is an answer of null.
    let window = unsafe { GetAncestor(part, GA_ROOT) };
    (!window.is_invalid()).then(|| window.into())
}

fn is_ours(window: Window) -> bool {
    let mut process = 0;
    // SAFETY: a window that is gone by now is an answer of zero.
    let thread = unsafe { GetWindowThreadProcessId(window.handle(), Some(&raw mut process)) };
    thread != 0 && process == std::process::id()
}

/// The windows that show, from the front to the back, or only the ones in front of `until`.
fn shown(until: Option<Window>) -> Vec<(Window, Rect<Physical>)> {
    let mut list = List {
        windows: Vec::new(),
        until,
        is_over: false,
    };
    let into = LPARAM((&raw mut list) as isize);
    // SAFETY: the function only runs during the call, with the list that lives through it.
    let listed = unsafe { EnumWindows(Some(add_window), into) };
    // One that is stopped halfway is an error too.
    if let Err(error) = listed
        && !list.is_over
    {
        tracing::debug!(%error, "not every window was listed");
    }
    let shown = list.windows.into_iter().filter_map(|window| {
        let state = state(window);
        let frame = state.frame.filter(|frame| !frame.is_empty())?;
        state.onscreen.then_some((window, frame))
    });
    shown.collect()
}

struct List {
    windows: Vec<Window>,
    until: Option<Window>,
    is_over: bool,
}

unsafe extern "system" fn add_window(window: HWND, into: LPARAM) -> BOOL {
    // SAFETY: it is the list of `shown`, which nothing else touches during the call.
    let list = unsafe { &mut *(into.0 as *mut List) };
    let window = Window::from(window);
    list.is_over = list.until == Some(window);
    if !list.is_over {
        list.windows.push(window);
    }
    (!list.is_over).into()
}
