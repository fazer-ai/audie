//! The window of the bar, on a thread of its own.

pub(super) mod dpi;
mod monitors;
pub(super) mod native;
pub(super) mod surface;

use std::sync::mpsc::sync_channel;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use accesskit_windows::SubclassingAdapter;
use audie_overlay::{Control, PointerEvent};
use audie_overlay_access::{Buttons, Place};
use audie_platform::PlatformError;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::WindowsAndMessaging::{WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE};

use self::dpi::InPixels;
pub(crate) use self::monitors::Monitors;
use self::native::{Handle, Message, POINTER_TAKEN, WAKE, Window};
use self::surface::Surface;
use super::failed;
use crate::bar::image::Image;
use crate::bar::pointer::{Input, Pointer};

pub(crate) type OnPointer = Arc<dyn Fn(PointerEvent) + Send + Sync>;

/// What the window has to do next.
pub(crate) enum Order {
    Show {
        image: Image,
        controls: Vec<Control>,
        corner: (i32, i32),
    },
    Hide,
    Close,
}

/// Only the last order matters, so a picture that was not shown in time is skipped.
#[derive(Clone, Default)]
struct Slot(Arc<Mutex<Option<Order>>>);

impl Slot {
    fn lock(&self) -> MutexGuard<'_, Option<Order>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The window, seen from outside its thread. It closes when this is dropped.
pub(crate) struct Panel {
    slot: Slot,
    handle: Handle,
}

impl Panel {
    pub(crate) fn open(on_pointer: OnPointer) -> Result<Self, PlatformError> {
        let slot = Slot::default();
        let orders = slot.clone();
        let (opened, ready) = sync_channel(1);
        thread::Builder::new()
            .name("audie-bar".to_owned())
            .spawn(move || {
                let _pixels = InPixels::on_this_thread();
                match Window::open() {
                    Ok(window) => {
                        drop(opened.send(Ok(window.handle())));
                        Bar::new(window, on_pointer).run(&orders);
                    }
                    Err(error) => drop(opened.send(Err(failed("the bar has no window", &error)))),
                }
            })
            .map_err(|error| PlatformError::Failed {
                detail: format!("the bar has no thread: {error}"),
            })?;
        let handle = ready.recv().unwrap_or_else(|_| {
            Err(PlatformError::Failed {
                detail: "the thread of the bar ended".to_owned(),
            })
        })?;
        Ok(Self { slot, handle })
    }

    /// Does not wait for the window.
    pub(crate) fn order(&self, order: Order) {
        *self.slot.lock() = Some(order);
        if let Err(error) = self.handle.post(WAKE) {
            tracing::warn!(%error, "the bar did not take an order");
        }
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        self.order(Order::Close);
    }
}

/// The side of the thread.
struct Bar {
    buttons: Buttons,
    /// Lets go of the window before it closes, so it comes first.
    adapter: SubclassingAdapter,
    window: Window,
    surface: Option<Surface>,
    visible: bool,
    pointer: Pointer,
    on_pointer: OnPointer,
}

impl Bar {
    fn new(window: Window, on_pointer: OnPointer) -> Self {
        let buttons = Buttons::default();
        let pressed = Arc::clone(&on_pointer);
        let presses = buttons.presses(move |event| pressed(event));
        Self {
            adapter: SubclassingAdapter::new(window.raw(), buttons.clone(), presses),
            buttons,
            window,
            surface: None,
            visible: false,
            pointer: Pointer::default(),
            on_pointer,
        }
    }

    fn run(mut self, orders: &Slot) {
        while let Some(message) = native::next_message() {
            if message.kind != WAKE {
                self.react(&message);
                continue;
            }
            // Taken before it is used, so the lock is free while the window is drawn.
            let order = orders.lock().take();
            match order {
                Some(Order::Show {
                    image,
                    controls,
                    corner,
                }) => self.show(&image, controls, corner),
                Some(Order::Hide) => self.hide(),
                Some(Order::Close) => break,
                None => {}
            }
        }
    }

    fn show(&mut self, image: &Image, controls: Vec<Control>, corner: (i32, i32)) {
        if let Err(error) = self.draw(image, corner) {
            // With the screen locked, for one. The next picture tries again.
            tracing::debug!(%error, "the bar was not drawn");
            return;
        }
        if !self.visible {
            self.window.show_above_all();
            self.visible = true;
        }
        self.name(controls);
    }

    /// Nothing is done for it until something asks for the buttons the first time.
    fn name(&mut self, controls: Vec<Control>) {
        if !self.buttons.set(controls, Place::WHOLE) {
            return;
        }
        if let Some(events) = self.adapter.update_if_active(|| self.buttons.tree()) {
            events.raise();
        }
    }

    fn draw(&mut self, image: &Image, corner: (i32, i32)) -> windows::core::Result<()> {
        let surface = match self.surface.take().filter(|surface| surface.fits(image)) {
            Some(surface) => surface,
            None => Surface::new((image.width, image.height))?,
        };
        self.surface
            .insert(surface)
            .put(image, self.window.raw(), corner)
    }

    fn hide(&mut self) {
        self.window.hide();
        self.visible = false;
        self.surface = None;
        self.name(Vec::new());
        self.tell(Input::Left);
    }

    fn react(&mut self, message: &Message) {
        let (x, y) = message.point();
        match message.kind {
            WM_MOUSEMOVE => {
                self.window.tell_when_pointer_leaves();
                self.tell(Input::Moved(x, y));
            }
            WM_LBUTTONDOWN => {
                // So that the button going up outside of the bar is heard too.
                self.window.capture_pointer();
                self.tell(Input::Down(x, y));
            }
            WM_LBUTTONUP => {
                self.tell(Input::Up(x, y));
                self.window.release_pointer();
            }
            WM_MOUSELEAVE => self.tell(Input::Left),
            POINTER_TAKEN => self.tell(Input::Taken),
            _ => native::dispatch(message),
        }
    }

    fn tell(&mut self, input: Input) {
        if let Some(event) = self.pointer.on(input) {
            (self.on_pointer)(event);
        }
    }
}

#[cfg(test)]
mod tests;
