//! A window station for the tests alone: its clipboard, windows and focus are not the ones of the
//! person using this computer, who sees nothing.
#![allow(unsafe_code, reason = "calls about window stations and windows")]

use std::sync::mpsc::channel;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};

use audie_user_text::UserText;
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::LoadLibraryW;
use windows::Win32::System::StationsAndDesktops::{
    CreateDesktopW, CreateWindowStationW, DESKTOP_CONTROL_FLAGS, GetProcessWindowStation,
    GetUserObjectInformationW, HDESK, SetProcessWindowStation, SetThreadDesktop, UOI_FLAGS,
    USEROBJECTFLAGS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, MSG,
    PostMessageW, RegisterClassW, SendMessageW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CREATE,
    WM_RENDERFORMAT, WNDCLASSW, WS_POPUP, WS_VISIBLE,
};
use windows::core::{HSTRING, PCWSTR, w};

use super::memory;
use crate::formats::{self, UNICODE_TEXT};

const HANG: u32 = WM_APP;
const END: u32 = WM_APP + 1;

const DESKTOP_ACCESS: u32 = 0x01FF;
const STATION_ACCESS: u32 = 0x037F;
const WSF_VISIBLE: u32 = 1;

/// A field that answers UI Automation by itself. The plain one does so only for some programs.
pub(super) const RICH_EDIT: &str = "RICHEDIT50W";

const PROMISE: &str = "audie-promise";

/// The process has one station and one clipboard, so the tests that use them take turns.
static TURN: Mutex<()> = Mutex::new(());

/// The desktop to work on, or `None` when the process is already where nobody sees it, as under SSH.
static DESKTOP: LazyLock<Option<isize>> = LazyLock::new(|| {
    if !is_seen_by_somebody() {
        return None;
    }
    // SAFETY: with no name, Windows makes one up from the session.
    let station = unsafe { CreateWindowStationW(None, 0, STATION_ACCESS, None) }.unwrap();
    // SAFETY: it was just made, and is never closed.
    unsafe { SetProcessWindowStation(station) }.unwrap();
    // SAFETY: the name is a constant that ends in zero.
    let desktop = unsafe {
        CreateDesktopW(
            w!("Default"),
            PCWSTR::null(),
            None,
            DESKTOP_CONTROL_FLAGS(0),
            DESKTOP_ACCESS,
            None,
        )
    }
    .unwrap();
    Some(desktop.0 as isize)
});

fn is_seen_by_somebody() -> bool {
    // SAFETY: it takes nothing, and what it gives is not closed.
    let station = unsafe { GetProcessWindowStation() }.unwrap();
    let mut flags = USEROBJECTFLAGS::default();
    // SAFETY: the size is that of the struct, which outlives the call.
    unsafe {
        GetUserObjectInformationW(
            HANDLE(station.0),
            UOI_FLAGS,
            Some((&raw mut flags).cast()),
            size_of::<USEROBJECTFLAGS>() as u32,
            None,
        )
    }
    .unwrap();
    flags.dwFlags & WSF_VISIBLE != 0
}

/// Moves the process and this thread there, before either has any window.
pub(super) fn enter() -> MutexGuard<'static, ()> {
    let turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    join();
    turn
}

fn join() {
    if let Some(desktop) = *DESKTOP {
        // SAFETY: the desktop is never closed, and this thread has no window yet.
        unsafe { SetThreadDesktop(HDESK(desktop as *mut _)) }.unwrap();
    }
}

/// A window of a class of the system, on a thread that answers for it. Both end when it is dropped.
pub(super) struct Window {
    pub handle: HWND,
    thread: Option<JoinHandle<()>>,
}

impl Window {
    pub(super) fn open(class: &'static str, text: &'static str, style: u32) -> Self {
        let (opened, handle) = channel();
        let thread = thread::spawn(move || {
            let window = open(class, text, style);
            opened.send(window.0 as isize).unwrap();
            answer();
            // SAFETY: the window is of this thread.
            unsafe { DestroyWindow(window) }.unwrap();
        });
        Self {
            handle: HWND(handle.recv().unwrap() as *mut _),
            thread: Some(thread),
        }
    }

    /// Waits for it to be done.
    pub(super) fn send(&self, message: u32, first: usize, second: isize) {
        // SAFETY: the messages used in the tests carry only numbers.
        unsafe {
            SendMessageW(
                self.handle,
                message,
                Some(WPARAM(first)),
                Some(LPARAM(second)),
            )
        };
    }

    /// The thread stops answering, as an app that hangs.
    pub(super) fn hang(&self) {
        self.post(HANG);
    }

    fn post(&self, message: u32) {
        // SAFETY: the message carries nothing.
        unsafe { PostMessageW(Some(self.handle), message, WPARAM(0), LPARAM(0)) }.unwrap();
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        self.post(END);
        let thread = self.thread.take().unwrap();
        thread.thread().unpark();
        thread.join().unwrap();
    }
}

fn answer() {
    let mut message = MSG::default();
    // SAFETY: it outlives the call.
    while unsafe { GetMessageW(&raw mut message, None, 0, 0) }.0 > 0 {
        match message.message {
            HANG => thread::park(),
            END => return,
            _ => {
                // SAFETY: the message is as Windows gave it.
                unsafe { DispatchMessageW(&raw const message) };
            }
        }
    }
}

/// A window on this thread, which nobody answers for.
pub(super) fn own_window() -> HWND {
    open("Static", "", 0)
}

fn open(class: &str, text: &str, style: u32) -> HWND {
    join();
    if class == RICH_EDIT {
        // SAFETY: a library of the system, which registers the class and stays loaded.
        unsafe { LoadLibraryW(w!("Msftedit.dll")) }.unwrap();
    }
    if class == PROMISE {
        register_promise();
    }
    // SAFETY: the class is one of the system, and the texts end in zero.
    unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            &HSTRING::from(class),
            &HSTRING::from(text),
            WS_POPUP | WS_VISIBLE | WINDOW_STYLE(style),
            10,
            10,
            300,
            200,
            None,
            None,
            None,
            None,
        )
    }
    .unwrap()
}

/// Promises text on the clipboard, and writes it only when somebody reads it, as Office does. The
/// window that made the promise has to stay.
pub(super) fn promise_text() -> Window {
    Window::open(PROMISE, "", 0)
}

fn register_promise() {
    let class = WNDCLASSW {
        lpfnWndProc: Some(keep_promise),
        lpszClassName: w!("audie-promise"),
        ..WNDCLASSW::default()
    };
    // The second time it is already there.
    // SAFETY: the procedure and the name live as long as the program.
    unsafe { RegisterClassW(&raw const class) };
}

extern "system" fn keep_promise(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_CREATE => {
            // SAFETY: the window is of this thread.
            unsafe { OpenClipboard(Some(window)) }.unwrap();
            // SAFETY: the clipboard is open.
            unsafe { EmptyClipboard() }.unwrap();
            // The answer is null, as the data, which the crate takes for an error.
            // SAFETY: the clipboard is open.
            drop(unsafe { SetClipboardData(UNICODE_TEXT, None) });
            // SAFETY: it was opened here.
            unsafe { CloseClipboard() }.unwrap();
            LRESULT(0)
        }
        WM_RENDERFORMAT => {
            let contents = formats::from_text(&UserText::new("prometido"));
            let mut block = memory::block_of(&contents.0[0].1).unwrap();
            let handle = HANDLE(std::mem::take(&mut *block).0);
            // SAFETY: the clipboard is open by who asked for it, and takes the block.
            unsafe { SetClipboardData(UNICODE_TEXT, Some(handle)) }.unwrap();
            LRESULT(0)
        }
        // SAFETY: these are the arguments Windows gave.
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}
