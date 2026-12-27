//! The panel as the highlight's thread sees it. AppKit is only touched on the main thread, so a
//! frame is left there for it, and one that was not drawn yet is replaced and not queued.

use std::cell::RefCell;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use audie_inplace::palette::Appearance;
use audie_inplace::space::AxPoints;
use audie_inplace::{Panel, PanelFrame, WindowRef};
use dispatch2::{DispatchQueue, MainThreadBound};
use objc2::MainThreadMarker;

use crate::host::WindowNumber;
use crate::sys::{self, Painter};

/// What the main thread has to do.
#[derive(Debug, PartialEq)]
pub(crate) enum Order {
    Show(PanelFrame<AxPoints>),
    KeepAbove(WindowNumber),
    Hide,
}

/// The order that waits for the main thread.
#[derive(Default)]
pub(crate) struct Inbox(Mutex<Option<Order>>);

impl Inbox {
    /// Whether the inbox was empty, so that the main thread has to be called.
    pub(crate) fn put(&self, order: Order) -> bool {
        let mut waiting = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let was_empty = waiting.is_none();
        // Showing a frame also puts it above its window, and a hidden panel stays where it is.
        if was_empty || !matches!(order, Order::KeepAbove(_)) {
            *waiting = Some(order);
        }
        was_empty
    }

    pub(crate) fn take(&self) -> Option<Order> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

#[derive(Default)]
struct Canvas {
    inbox: Inbox,
    /// Made with the first frame.
    painter: OnceLock<MainThreadBound<RefCell<Painter>>>,
}

impl Canvas {
    fn obey(&self, main: MainThreadMarker) {
        let Some(order) = self.inbox.take() else {
            return;
        };
        let painter = match &order {
            Order::Show(_) => Some(
                self.painter
                    .get_or_init(|| MainThreadBound::new(RefCell::new(Painter::new(main)), main)),
            ),
            Order::KeepAbove(_) | Order::Hide => self.painter.get(),
        };
        let Some(painter) = painter else { return };
        let mut painter = painter.get(main).borrow_mut();
        match order {
            Order::Show(frame) => {
                if let Some(window) = frame.window.get() {
                    painter.show(&frame.layout, *window);
                }
            }
            Order::KeepAbove(window) => painter.put_above(window),
            Order::Hide => painter.hide(),
        }
    }
}

pub(crate) struct MacPanel {
    /// Only `None` while it is dropped.
    canvas: Option<Arc<Canvas>>,
}

impl MacPanel {
    pub(crate) fn new() -> Self {
        Self {
            canvas: Some(Arc::default()),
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

/// The panel closes on the main thread, which may be waiting for this one: it is left there, not
/// waited for.
impl Drop for MacPanel {
    fn drop(&mut self) {
        let canvas = self.canvas.take();
        on_main(move |_| drop(canvas));
    }
}

fn on_main(work: impl FnOnce(MainThreadMarker) + Send + 'static) {
    DispatchQueue::main().exec_async(move || {
        if let Some(main) = MainThreadMarker::new() {
            work(main);
        }
    });
}

impl Panel<AxPoints> for MacPanel {
    fn show(&mut self, frame: &PanelFrame<AxPoints>) {
        self.order(Order::Show(frame.clone()));
    }

    fn keep_above(&mut self, window: &WindowRef) {
        if let Some(window) = window.get() {
            self.order(Order::KeepAbove(*window));
        }
    }

    fn hide(&mut self) {
        self.order(Order::Hide);
    }

    fn appearance(&self) -> Appearance {
        sys::appearance()
    }
}
