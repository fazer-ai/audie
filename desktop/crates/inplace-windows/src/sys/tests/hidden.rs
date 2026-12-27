#![allow(
    unsafe_code,
    reason = "a window of another program, played by this one"
)]

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS,
};
use windows::Win32::System::ApplicationInstallationAndServicing::{
    ACTCTXW, ActivateActCtx, CreateActCtxW, DeactivateActCtx,
};
use windows::Win32::System::LibraryLoader::LoadLibraryW;
use windows::Win32::UI::Controls::EM_SETSEL;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, ES_AUTOVSCROLL, ES_MULTILINE, ES_NOHIDESEL,
    GWL_EXSTYLE, GetMessageW, LWA_ALPHA, MSG, PostMessageW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SWP_SHOWWINDOW, SendMessageW, SetLayeredWindowAttributes, SetWindowLongPtrW,
    SetWindowPos, SetWindowTextW, WINDOW_STYLE, WM_APP, WM_SETFONT, WS_CHILD, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE,
};
use windows::core::{HSTRING, PCWSTR, w};

use super::super::windows::PhysicalPixels;
use crate::host::Window;

/// Flags of `ACTCTXW`, which the crate does not name.
const ASSEMBLY_DIRECTORY: u32 = 0x4;
const RESOURCE_NAME: u32 = 0x8;

const CLOSE: u32 = WM_APP;
const HANG: u32 = WM_APP + 1;

/// How long anything here is waited for.
pub const LIMIT: Duration = Duration::from_secs(10);

/// Waits for another thread to get somewhere.
pub fn until(what: &str, done: impl Fn() -> bool) {
    let limit = Instant::now() + LIMIT;
    while !done() {
        assert!(Instant::now() < limit, "waited too long: {what}");
        thread::yield_now();
    }
}

/// One at a time for the tests that ask UI Automation about a window: while the one with an app that
/// hangs waits, the others of this process may get no answer either.
pub fn turn() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A window of an app with one text in it, all selected.
pub struct Hidden {
    pub window: Window,
    pub control: Window,
    wake: Sender<()>,
    thread: Option<JoinHandle<()>>,
}

impl Hidden {
    /// `class` is that of the control: `EDIT` or `RICHEDIT50W`.
    pub fn open(class: &'static str, text: &str) -> Self {
        let text = text.to_owned();
        let (ready, opened) = mpsc::channel();
        let (wake, asleep) = mpsc::channel();
        let thread = thread::spawn(move || {
            let _pixels = PhysicalPixels::enter();
            let (window, control) = make(class, &text);
            ready
                .send((Window::from(window), Window::from(control)))
                .unwrap();
            pump(&asleep);
            // SAFETY: the window is of this thread.
            unsafe { DestroyWindow(window) }.unwrap();
        });
        let (window, control) = opened.recv_timeout(LIMIT).unwrap();
        Self {
            window,
            control,
            wake,
            thread: Some(thread),
        }
    }

    /// The app stops answering, until [`answer`](Self::answer).
    pub fn hang(&self) {
        self.post(HANG);
    }

    pub fn answer(&self) {
        self.wake.send(()).unwrap();
    }

    fn post(&self, message: u32) {
        // SAFETY: it leaves a number in the queue of the thread.
        unsafe { PostMessageW(Some(self.window.handle()), message, WPARAM(0), LPARAM(0)) }.unwrap();
    }
}

impl Drop for Hidden {
    fn drop(&mut self) {
        self.post(CLOSE);
        self.thread.take().unwrap().join().unwrap();
    }
}

fn pump(asleep: &Receiver<()>) {
    let mut message = MSG::default();
    // SAFETY: the pointer is to a value of ours.
    while unsafe { GetMessageW(&raw mut message, None, 0, 0) }.0 > 0 {
        match message.message {
            CLOSE => return,
            HANG => asleep.recv_timeout(LIMIT).unwrap(),
            // SAFETY: the message came from the queue.
            _ => drop(unsafe { DispatchMessageW(&raw const message) }),
        }
    }
}

fn make(class: &str, text: &str) -> (HWND, HWND) {
    let _themed = Themed::enter();
    // SAFETY: a library of the system, which only registers the class of the rich edit.
    unsafe { LoadLibraryW(w!("msftedit.dll")) }.unwrap();
    // SAFETY: the strings are constants, and there is nothing to outlive the call.
    let window = unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            w!("Static"),
            None,
            WS_POPUP,
            100,
            100,
            600,
            300,
            None,
            None,
            None,
            None,
        )
    }
    .unwrap();
    // SAFETY: the window is ours.
    let transparent = unsafe { SetLayeredWindowAttributes(window, COLORREF(0), 0, LWA_ALPHA) };
    if let Err(error) = transparent {
        // Over SSH there is no composition. Nobody sees that desktop, so a plain window does no harm.
        println!("no screen here: {error}");
        let plain = (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW).0;
        // SAFETY: the window is ours.
        unsafe { SetWindowLongPtrW(window, GWL_EXSTYLE, plain as isize) };
    }
    let style = ES_MULTILINE | ES_AUTOVSCROLL | ES_NOHIDESEL;
    // SAFETY: the strings live through the call, and the window is ours.
    let control = unsafe {
        CreateWindowExW(
            Default::default(),
            &HSTRING::from(class),
            None,
            WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style as u32),
            0,
            0,
            600,
            300,
            Some(window),
            None,
            None,
            None,
        )
    }
    .unwrap();
    // SAFETY: the name is a constant. The font lives until the process ends.
    let font = unsafe {
        CreateFontW(
            -20,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            w!("Consolas"),
        )
    };
    // SAFETY: the control is of this thread and the font is alive.
    unsafe {
        SendMessageW(
            control,
            WM_SETFONT,
            Some(WPARAM(font.0 as usize)),
            Some(LPARAM(0)),
        )
    };
    // SAFETY: the control is ours and the text lives through the call.
    unsafe { SetWindowTextW(control, &HSTRING::from(text)) }.unwrap();
    // SAFETY: the control is ours. From the start to the end.
    unsafe { SendMessageW(control, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1))) };
    // Not by `ShowWindow`, which the first time obeys whoever started the program.
    let shown = SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER;
    // SAFETY: the window is ours, and this never gives it the focus.
    unsafe { SetWindowPos(window, None, 0, 0, 0, 0, shown) }.unwrap();
    (window, control)
}

/// While it lives, this thread makes the controls of version 6, which nearly every app has. Only
/// their edit control tells UI Automation about its text. An app asks for them in its manifest,
/// and a test has none, so this borrows that of the shell.
struct Themed(usize);

impl Themed {
    fn enter() -> Self {
        let manifest = ACTCTXW {
            cbSize: size_of::<ACTCTXW>() as u32,
            dwFlags: RESOURCE_NAME | ASSEMBLY_DIRECTORY,
            lpSource: w!("shell32.dll"),
            lpAssemblyDirectory: w!(r"C:\Windows\System32"),
            lpResourceName: PCWSTR(124 as *const u16),
            ..Default::default()
        };
        // SAFETY: the strings are constants and the resource is a number, as the flag says.
        let context = unsafe { CreateActCtxW(&raw const manifest) }.unwrap();
        let mut cookie = 0;
        // SAFETY: the context was just made. It lives until the process ends.
        unsafe { ActivateActCtx(Some(context), &raw mut cookie) }.unwrap();
        // SAFETY: a library of the system, which registers the controls.
        unsafe { LoadLibraryW(w!("comctl32.dll")) }.unwrap();
        Self(cookie)
    }
}

impl Drop for Themed {
    fn drop(&mut self) {
        // SAFETY: the cookie is that of this thread.
        unsafe { DeactivateActCtx(0, self.0) }.unwrap();
    }
}
