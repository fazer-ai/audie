#![allow(unsafe_code, reason = "calls about the monitors")]

use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

use super::dpi::InPixels;
use crate::bar::place::{Screen, Screens};

/// The monitors of this computer.
pub(crate) struct Monitors;

impl Screens for Monitors {
    fn pointed(&self) -> Option<Screen> {
        let _pixels = InPixels::on_this_thread();
        let mut pointer = POINT::default();
        // SAFETY: it outlives the call. When it fails, as with the screen locked, it stays at the
        // origin, which is on the main monitor.
        drop(unsafe { GetCursorPos(&raw mut pointer) });
        // SAFETY: it takes two numbers.
        let monitor = unsafe { MonitorFromPoint(pointer, MONITOR_DEFAULTTOPRIMARY) };
        describe(monitor)
    }

    fn again(&self, handle: isize) -> Option<Screen> {
        let _pixels = InPixels::on_this_thread();
        describe(HMONITOR(handle as *mut _))
    }
}

/// `None` when it is not there any more.
fn describe(monitor: HMONITOR) -> Option<Screen> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..MONITORINFO::default()
    };
    // SAFETY: a handle that is no monitor is an error, and the struct says its size.
    unsafe { GetMonitorInfoW(monitor, &raw mut info) }
        .ok()
        .ok()?;
    let (mut dpi, mut same) = (0, 0);
    // SAFETY: the same for the handle, and both numbers outlive the call.
    unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &raw mut dpi, &raw mut same) }.ok()?;
    let area = info.rcWork;
    Some(Screen {
        handle: monitor.0 as isize,
        left: area.left,
        top: area.top,
        right: area.right,
        bottom: area.bottom,
        dpi,
    })
}
