#![allow(
    unsafe_code,
    reason = "the panel is a window, drawn with the calls of windows"
)]

use std::io;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};

use audie_inplace::palette::Appearance;
use audie_inplace::space::Physical;
use audie_inplace::{Panel, PanelFrame, WindowRef};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DispatchMessageW, GW_HWNDPREV, GWL_EXSTYLE, GetMessageW, GetWindow,
    GetWindowLongPtrW, HWND_NOTOPMOST, HWND_TOPMOST, MSG, PostMessageW, SW_HIDE, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_SHOWWINDOW, SetWindowPos, ShowWindow, ULW_ALPHA,
    UpdateLayeredWindow, WINDOW_EX_STYLE, WM_APP, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{Result, w};

use super::canvas::Canvas;
use super::windows::{PhysicalPixels, dark_system, visible};
use crate::host::{Source, Window};
use crate::orders::{Order, Orders};
use crate::sheet::Sheet;
use crate::stacking::{Stack, Step, steps};
use crate::tone;

/// There is an order to carry out.
const ORDER: u32 = WM_APP;
const CLOSE: u32 = WM_APP + 1;

/// Clicks go through, it takes no focus, and it is not in the task bar nor in Alt+Tab.
const STYLE: WINDOW_EX_STYLE = WINDOW_EX_STYLE(
    WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0,
);

/// The window of the highlight, on a thread of its own. Dropping it closes the window and waits for
/// the thread.
pub(crate) struct LayeredPanel {
    orders: Arc<Orders>,
    window: Window,
    thread: Option<JoinHandle<()>>,
    appearance: Arc<Mutex<Option<Appearance>>>,
}

impl LayeredPanel {
    /// `appearance` is that of the last text that was found.
    pub(crate) fn open(appearance: Arc<Mutex<Option<Appearance>>>) -> io::Result<Self> {
        let orders = Arc::new(Orders::default());
        let (ready, opened) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("in-place-panel".into())
            .spawn({
                let orders = Arc::clone(&orders);
                move || run(&orders, &ready)
            })?;
        let window = opened
            .recv()
            .map_err(|_| io::Error::other("the panel of the highlight did not open"))??;
        Ok(Self {
            orders,
            window,
            thread: Some(thread),
            appearance,
        })
    }

    #[cfg(test)]
    pub(crate) fn window(&self) -> Window {
        self.window
    }

    fn put(&self, order: Order) {
        if self.orders.put(order) {
            self.post(ORDER);
        }
    }

    fn post(&self, message: u32) {
        let window = Some(self.window.handle());
        // SAFETY: it only leaves a number in the queue of the thread of the panel.
        if let Err(error) = unsafe { PostMessageW(window, message, WPARAM(0), LPARAM(0)) } {
            tracing::warn!(%error, "in-place highlight: the panel is gone");
        }
    }
}

impl Panel<Physical> for LayeredPanel {
    fn show(&mut self, frame: &PanelFrame<Physical>) {
        self.put(Order::Show(frame.clone()));
    }

    fn keep_above(&mut self, window: &WindowRef) {
        if let Some(source) = window.get::<Source>() {
            self.put(Order::KeepAbove(source.clone()));
        }
    }

    fn hide(&mut self) {
        self.put(Order::Hide);
    }

    fn appearance(&self) -> Appearance {
        let known = *self
            .appearance
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        known.unwrap_or_else(|| tone::named(dark_system()))
    }
}

impl Drop for LayeredPanel {
    fn drop(&mut self) {
        self.post(CLOSE);
        if self
            .thread
            .take()
            .is_some_and(|thread| thread.join().is_err())
        {
            tracing::warn!("in-place highlight: the panel panicked");
        }
    }
}

fn run(orders: &Orders, ready: &Sender<Result<Window>>) {
    let _pixels = PhysicalPixels::enter();
    let mut stage = match Stage::open() {
        Ok(stage) => stage,
        Err(error) => {
            if ready.send(Err(error)).is_err() {
                tracing::debug!("nobody waits for the panel");
            }
            return;
        }
    };
    if ready.send(Ok(stage.window.into())).is_err() {
        return;
    }
    let mut message = MSG::default();
    // SAFETY: the pointer is to a value of ours. Less than one is the end or an error.
    while unsafe { GetMessageW(&raw mut message, None, 0, 0) }.0 > 0 {
        match message.message {
            ORDER => {
                if let Some(order) = orders.take() {
                    stage.carry_out(order);
                }
            }
            CLOSE => break,
            _ => {
                // SAFETY: the message came from the queue.
                unsafe { DispatchMessageW(&raw const message) };
            }
        }
    }
}

/// The window, on its own thread. Windows destroys it when the thread ends.
struct Stage {
    window: HWND,
    canvas: Canvas,
}

impl Stage {
    fn open() -> Result<Self> {
        let canvas = Canvas::new()?;
        // The panel answers nothing and paints itself from outside, so a class of the system does.
        // SAFETY: the strings are constants, and nothing has to outlive the call.
        let window = unsafe {
            CreateWindowExW(
                STYLE,
                w!("Static"),
                None,
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                None,
                None,
            )
        }?;
        Ok(Self { window, canvas })
    }

    fn carry_out(&mut self, order: Order) {
        let done = match order {
            Order::Show(frame) => self.show(&frame),
            Order::KeepAbove(source) => self.put_above(&source),
            Order::Hide => {
                self.hide();
                Ok(())
            }
        };
        // Better no highlight than one that is wrong, or over the wrong window.
        if let Err(error) = done {
            tracing::debug!(%error, "in-place highlight: the panel was not updated");
            self.hide();
        }
    }

    fn show(&mut self, frame: &PanelFrame<Physical>) -> Result<()> {
        let Some(source) = frame.window.get::<Source>() else {
            self.hide();
            return Ok(());
        };
        let sheet = Sheet::around(&frame.layout.frame);
        let device = self.canvas.paint(frame, sheet, source.gdi_text)?;
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let (at, from) = (
            POINT {
                x: sheet.x,
                y: sheet.y,
            },
            POINT::default(),
        );
        let size = SIZE {
            cx: sheet.width,
            cy: sheet.height,
        };
        // The place, the size and the pixels in one call: apart, a word would show cut.
        // SAFETY: the pointers are to values of ours, and the device holds `size` pixels.
        unsafe {
            UpdateLayeredWindow(
                self.window,
                None,
                Some(&raw const at),
                Some(&raw const size),
                Some(device),
                Some(&raw const from),
                COLORREF(0),
                Some(&raw const blend),
                ULW_ALPHA,
            )
        }?;
        self.put_above(source)
    }

    fn hide(&mut self) {
        // SAFETY: the window is ours. The answer is whether it was visible.
        let _was_visible = unsafe { ShowWindow(self.window, SW_HIDE) };
        self.canvas.clear();
    }

    fn put_above(&self, source: &Source) -> Result<()> {
        let put = steps(self.stack(source.window.handle()))
            .into_iter()
            .try_for_each(|step| self.take_step(step));
        if put.is_err() {
            // The window next to it may be of a program with more rights than this one.
            source.refuse();
        }
        put
    }

    fn stack(&self, source: HWND) -> Stack {
        let before = previous(source);
        let next_to_it = before == Some(self.window);
        Stack {
            in_place: next_to_it && visible(self.window),
            above: if next_to_it {
                previous(self.window)
            } else {
                before
            }
            .map(Window::from),
            source_topmost: is_topmost(source),
            panel_topmost: is_topmost(self.window),
        }
    }

    fn take_step(&self, step: Step) -> Result<()> {
        let after = match step {
            Step::LeaveTopmost => HWND_NOTOPMOST,
            Step::After(window) => window.handle(),
            Step::Topmost => HWND_TOPMOST,
        };
        let only_order = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
        // SAFETY: the window is ours, and one to go after that is gone is an error.
        unsafe {
            SetWindowPos(
                self.window,
                Some(after),
                0,
                0,
                0,
                0,
                only_order | SWP_SHOWWINDOW,
            )
        }
    }
}

/// The window right above another one, visible or not.
fn previous(window: HWND) -> Option<HWND> {
    // SAFETY: a window that is gone, or the first one, is an error.
    unsafe { GetWindow(window, GW_HWNDPREV) }.ok()
}

fn is_topmost(window: HWND) -> bool {
    // SAFETY: a window that is gone is an answer of zero.
    let style = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) };
    style & (WS_EX_TOPMOST.0 as isize) != 0
}
