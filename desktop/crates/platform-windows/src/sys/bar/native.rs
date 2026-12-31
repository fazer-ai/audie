//! The window itself and its messages.
#![allow(unsafe_code, reason = "calls about windows")]

use windows::Win32::Foundation::{
    ERROR_CLASS_ALREADY_EXISTS, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, HWND_TOPMOST,
    IDC_ARROW, LoadCursorW, MA_NOACTIVATE, MSG, PostMessageW, RegisterClassW, SW_HIDE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetWindowPos, ShowWindow, WM_APP,
    WM_CAPTURECHANGED, WM_DPICHANGED, WM_MOUSEACTIVATE, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{Error, PCWSTR, Result as Returned, w};

/// There is an order for the bar.
pub(super) const WAKE: u32 = WM_APP;
/// Another window took the pointer.
pub(super) const POINTER_TAKEN: u32 = WM_APP + 1;

const CLASS: PCWSTR = w!("audie-bar");

/// Closes when dropped. Only for the thread that opened it.
pub(super) struct Window(HWND);

impl Window {
    /// Hidden, over the other windows, and never the active one. As it is no window of the task bar,
    /// Windows shows it on every virtual desktop.
    pub(super) fn open() -> Returned<Self> {
        // SAFETY: with no name, it is the program itself, which stays loaded.
        let module = HINSTANCE::from(unsafe { GetModuleHandleW(None) }?);
        register(module)?;
        // SAFETY: the class is registered, and its procedure uses nothing of ours.
        let window = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                CLASS,
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(module),
                None,
            )
        }?;
        Ok(Self(window))
    }

    pub(super) fn raw(&self) -> HWND {
        self.0
    }

    pub(super) fn handle(&self) -> Handle {
        Handle(self.0.0 as isize)
    }

    /// Also over the ones that asked to be over the others before.
    pub(super) fn show_above_all(&self) {
        // SAFETY: the window is alive.
        let shown = unsafe {
            SetWindowPos(
                self.0,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
        };
        if let Err(error) = shown {
            tracing::debug!(%error, "the bar did not come to the front");
        }
    }

    pub(super) fn hide(&self) {
        // What it returns is whether the window was visible.
        // SAFETY: the window is alive.
        let _was_visible = unsafe { ShowWindow(self.0, SW_HIDE) };
    }

    /// Windows says it once, so this is asked for again at each move.
    pub(super) fn tell_when_pointer_leaves(&self) {
        let mut request = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: self.0,
            dwHoverTime: 0,
        };
        // SAFETY: the window is alive, and the struct says its size and outlives the call.
        if let Err(error) = unsafe { TrackMouseEvent(&raw mut request) } {
            tracing::debug!(%error, "the pointer is not followed");
        }
    }

    pub(super) fn capture_pointer(&self) {
        // What it returns is the window that had it.
        // SAFETY: the window is alive and of this thread.
        let _before = unsafe { SetCapture(self.0) };
    }

    pub(super) fn release_pointer(&self) {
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

/// The window as another thread may use it.
#[derive(Clone, Copy)]
pub(super) struct Handle(isize);

impl Handle {
    pub(super) fn post(self, message: u32) -> Returned<()> {
        post(self.window(), message)
    }

    pub(super) fn window(self) -> HWND {
        HWND(self.0 as *mut _)
    }
}

fn post(window: HWND, message: u32) -> Returned<()> {
    // SAFETY: the message carries nothing. A window that has closed is an error.
    unsafe { PostMessageW(Some(window), message, WPARAM(0), LPARAM(0)) }
}

fn register(module: HINSTANCE) -> Returned<()> {
    // SAFETY: with no module, it is one of the pointers of the system.
    let cursor = unsafe { LoadCursorW(None, IDC_ARROW) }?;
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
    // A second bar finds the class of the first.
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
    match message {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        // The next picture comes in the size of the new scale.
        WM_DPICHANGED => LRESULT(0),
        WM_CAPTURECHANGED => {
            drop(post(window, POINTER_TAKEN));
            LRESULT(0)
        }
        // SAFETY: these are the arguments Windows gave.
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

pub(in crate::sys) struct Message {
    pub kind: u32,
    raw: MSG,
}

impl Message {
    /// Where the pointer was, from the top left corner of the window. Negative when it is out of it.
    pub(in crate::sys) fn point(&self) -> (f64, f64) {
        let [x_low, x_high, y_low, y_high, ..] = self.raw.lParam.0.to_le_bytes();
        (
            i16::from_le_bytes([x_low, x_high]).into(),
            i16::from_le_bytes([y_low, y_high]).into(),
        )
    }
}

/// Waits for the next one. `None` when there will be no more.
pub(in crate::sys) fn next_message() -> Option<Message> {
    let mut raw = MSG::default();
    // SAFETY: `raw` outlives the call.
    let got = unsafe { GetMessageW(&raw mut raw, None, 0, 0) };
    (got.0 > 0).then_some(Message {
        kind: raw.message,
        raw,
    })
}

pub(in crate::sys) fn dispatch(message: &Message) {
    // What it returns is the answer of the procedure, which nobody asked for.
    // SAFETY: the message is as Windows gave it.
    let _answer = unsafe { DispatchMessageW(&raw const message.raw) };
}
