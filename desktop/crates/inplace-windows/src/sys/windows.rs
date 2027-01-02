#![allow(unsafe_code, reason = "windows and displays are asked by handle")]

use std::ffi::c_void;
use std::mem::size_of;

use audie_inplace::WindowState;
use audie_inplace::space::{Physical, Rect, Scale};
use windows::Win32::Foundation::{ERROR_SUCCESS, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWINDOWATTRIBUTE,
    DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MonitorFromRect,
    MonitorFromWindow,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor,
    MDT_EFFECTIVE_DPI, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_STYLE, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId,
    IsIconic, WS_VISIBLE,
};
use windows::core::{BOOL, w};

use crate::host::Window;

/// The dots per inch of a display at 100%.
const BASE_DPI: f64 = 96.0;

impl Window {
    pub(crate) fn handle(self) -> HWND {
        HWND(self.0 as *mut c_void)
    }
}

impl From<HWND> for Window {
    fn from(window: HWND) -> Self {
        Self(window.0 as isize)
    }
}

/// While it lives, this thread gets and gives pixels of the display itself. A thread that does not
/// know about scales gets coordinates divided by them.
pub(crate) struct PhysicalPixels(DPI_AWARENESS_CONTEXT);

impl PhysicalPixels {
    pub(crate) fn enter() -> Self {
        // SAFETY: it only changes how this thread sees coordinates.
        Self(unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) })
    }
}

impl Drop for PhysicalPixels {
    fn drop(&mut self) {
        // SAFETY: the context is what this thread had. A null one changes nothing.
        unsafe { SetThreadDpiAwarenessContext(self.0) };
    }
}

pub(crate) fn rect(r: &RECT) -> Rect<Physical> {
    Rect::new(
        f64::from(r.left),
        f64::from(r.top),
        f64::from(r.right - r.left),
        f64::from(r.bottom - r.top),
    )
}

/// The window in front and its process.
pub(crate) fn foreground() -> Option<(Window, u32)> {
    // SAFETY: it takes nothing.
    let window = unsafe { GetForegroundWindow() };
    if window.is_invalid() {
        return None;
    }
    let mut process = 0;
    // SAFETY: a window that is gone by now is an answer of zero.
    let thread = unsafe { GetWindowThreadProcessId(window, Some(&raw mut process)) };
    (thread != 0).then(|| (window.into(), process))
}

pub(crate) fn state(window: Window) -> WindowState<Physical> {
    let window = window.handle();
    // Not zero for a window of another virtual desktop, whose text still says where it was.
    let cloaked = attribute::<u32>(window, DWMWA_CLOAKED).unwrap_or(0) != 0;
    // SAFETY: a handle that is not of a window anymore is an answer of false.
    let minimized = unsafe { IsIconic(window) }.as_bool();
    WindowState {
        frame: frame(window),
        onscreen: visible(window) && !minimized && !cloaked,
        // The panel is right above the window, so what covers one covers the other.
        occluders: Vec::new(),
    }
}

/// Whether a window of the desktop is shown. `IsWindowVisible` also asks whether the desktop is, and
/// that of a service or of a session over SSH, where the tests run, never is.
pub(super) fn visible(window: HWND) -> bool {
    // SAFETY: a window that is gone is an answer of zero.
    let style = unsafe { GetWindowLongPtrW(window, GWL_STYLE) };
    style & (WS_VISIBLE.0 as isize) != 0
}

/// What shows of the window, without the invisible border around it that can be dragged.
fn frame(window: HWND) -> Option<Rect<Physical>> {
    if let Some(frame) = attribute::<RECT>(window, DWMWA_EXTENDED_FRAME_BOUNDS) {
        return Some(rect(&frame));
    }
    let _pixels = PhysicalPixels::enter();
    let mut frame = RECT::default();
    // SAFETY: the pointer is to a rectangle of ours.
    unsafe { GetWindowRect(window, &raw mut frame) }.ok()?;
    Some(rect(&frame))
}

/// Whether the window asked for a dark frame.
pub(crate) fn dark(window: Window) -> Option<bool> {
    attribute::<BOOL>(window.handle(), DWMWA_USE_IMMERSIVE_DARK_MODE).map(BOOL::as_bool)
}

/// `T` has to be the plain type that the attribute is documented to have.
fn attribute<T: Default>(window: HWND, attribute: DWMWINDOWATTRIBUTE) -> Option<T> {
    let mut value = T::default();
    let size = u32::try_from(size_of::<T>()).ok()?;
    // SAFETY: the pointer is to a value of ours, of the size given.
    unsafe { DwmGetWindowAttribute(window, attribute, (&raw mut value).cast(), size) }.ok()?;
    Some(value)
}

/// What the user chose for apps in the settings of Windows.
pub(crate) fn dark_system() -> bool {
    let mut light = 1u32;
    let mut size = u32::try_from(size_of::<u32>()).unwrap_or(0);
    // SAFETY: the pointers are to a number of ours and to its size, and only a number is accepted.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut light).cast()),
            Some(&raw mut size),
        )
    };
    read == ERROR_SUCCESS && light == 0
}

pub(crate) fn scale(window: Window) -> Scale {
    let _pixels = PhysicalPixels::enter();
    // SAFETY: with this flag there is always an answer, even for a window that is gone.
    scale_of(unsafe { MonitorFromWindow(window.handle(), MONITOR_DEFAULTTONEAREST) })
}

/// The one of the display that most of `area` is on.
pub(crate) fn scale_at(area: &Rect<Physical>) -> Scale {
    let _pixels = PhysicalPixels::enter();
    let area = RECT {
        left: area.x as i32,
        top: area.y as i32,
        right: area.max_x() as i32,
        bottom: area.max_y() as i32,
    };
    // SAFETY: the pointer is to a rectangle of ours, and with this flag there is always an answer.
    scale_of(unsafe { MonitorFromRect(&raw const area, MONITOR_DEFAULTTONEAREST) })
}

fn scale_of(display: HMONITOR) -> Scale {
    let (mut across, mut down) = (0, 0);
    // SAFETY: the pointers are to numbers of ours.
    let asked =
        unsafe { GetDpiForMonitor(display, MDT_EFFECTIVE_DPI, &raw mut across, &raw mut down) };
    asked.map_or(Scale::ONE, |()| Scale::new(f64::from(down) / BASE_DPI))
}

pub(crate) fn displays() -> Vec<Rect<Physical>> {
    let _pixels = PhysicalPixels::enter();
    let mut displays: Vec<Rect<Physical>> = Vec::new();
    let into = LPARAM((&raw mut displays) as isize);
    // SAFETY: the function only runs during the call, with the list that lives through it.
    let all = unsafe { EnumDisplayMonitors(None, None, Some(add_display), into) };
    if !all.as_bool() {
        tracing::debug!("not every display was listed");
    }
    displays
}

unsafe extern "system" fn add_display(_: HMONITOR, _: HDC, frame: *mut RECT, into: LPARAM) -> BOOL {
    // SAFETY: it is the list of `displays`, which nothing else touches during the call.
    let displays = unsafe { &mut *(into.0 as *mut Vec<Rect<Physical>>) };
    // SAFETY: Windows gives the frame of the display, valid during the call.
    displays.push(rect(unsafe { &*frame }));
    true.into()
}
