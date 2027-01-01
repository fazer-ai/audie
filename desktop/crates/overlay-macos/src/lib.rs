//! `audie-overlay` on macOS: a panel over every app that shows the picture and takes no focus.
//!
//! [`MacBar`] is used from the thread of the bar, and leaves each picture for the main thread, the
//! only one that may touch AppKit. The app has to be running its main run loop.
//!
//! The panel is larger than the picture and stays as it is while the bar changes its size: the frame
//! of a window and what is in it reach the screen separately, so a window that follows the bar shows
//! it cut. The empty part takes no click: the panel ignores the mouse unless the pointer is over the
//! bar itself, which it learns from the moves of the mouse, only while the bar is up.
//!
//! VoiceOver finds the buttons under the view of the panel, and pressing one brings no app to the
//! front.
#![cfg(target_os = "macos")]

mod inbox;
mod placement;
mod screen;
mod sys;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use audie_overlay::{BarWindow, Control, Picture, PointerEvent, Spot};
use dispatch2::{DispatchQueue, MainThreadBound};
use objc2::MainThreadMarker;

use inbox::{Inbox, Order};
use screen::Choice;
use sys::{Displays, Surface};

type Pointer = Arc<dyn Fn(PointerEvent) + Send + Sync>;

/// The window of the bar. It is made with the first picture.
pub struct MacBar {
    choice: Mutex<Choice>,
    /// Only `None` while it is dropped.
    canvas: Option<Arc<Canvas>>,
}

struct Canvas {
    pointer: Pointer,
    inbox: Inbox,
    surface: OnceLock<MainThreadBound<Rc<RefCell<Surface>>>>,
}

impl MacBar {
    /// `pointer` is called on the main thread, so it must return at once.
    #[must_use]
    pub fn new(pointer: impl Fn(PointerEvent) + Send + Sync + 'static) -> Self {
        Self {
            choice: Mutex::default(),
            canvas: Some(Arc::new(Canvas {
                pointer: Arc::new(pointer),
                inbox: Inbox::default(),
                surface: OnceLock::new(),
            })),
        }
    }

    fn order(&self, order: Order) {
        let Some(canvas) = &self.canvas else { return };
        if canvas.inbox.put(order) {
            let canvas = Arc::clone(canvas);
            on_main(move |main| canvas.obey(main));
        }
    }
}

impl BarWindow for MacBar {
    fn scale(&self) -> f64 {
        let mut choice = self.choice.lock().unwrap_or_else(PoisonError::into_inner);
        choice.display(&Displays).scale
    }

    fn show(&mut self, picture: Picture, controls: Vec<Control>, spot: Spot) {
        let choice = self
            .choice
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner);
        let display = choice.keep(&Displays);
        self.order(Order::Show {
            picture,
            controls,
            spot,
            display,
        });
    }

    fn hide(&mut self) {
        *self
            .choice
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner) = Choice::default();
        self.order(Order::Hide);
    }
}

/// The panel closes on the main thread, which may be waiting for this one: it is left there, not
/// waited for.
impl Drop for MacBar {
    fn drop(&mut self) {
        let canvas = self.canvas.take();
        on_main(move |_| drop(canvas));
    }
}

impl Canvas {
    fn obey(&self, main: MainThreadMarker) {
        match self.inbox.take() {
            Some(Order::Show {
                picture,
                controls,
                spot,
                display,
            }) => {
                let surface = self.surface.get_or_init(|| {
                    MainThreadBound::new(Surface::new(Arc::clone(&self.pointer), main), main)
                });
                Surface::show(surface.get(main), picture, controls, spot, display);
            }
            Some(Order::Hide) => {
                if let Some(surface) = self.surface.get() {
                    surface.get(main).borrow_mut().hide();
                }
            }
            None => {}
        }
    }
}

fn on_main(work: impl FnOnce(MainThreadMarker) + Send + 'static) {
    DispatchQueue::main().exec_async(move || {
        if let Some(main) = MainThreadMarker::new() {
            work(main);
        }
    });
}
