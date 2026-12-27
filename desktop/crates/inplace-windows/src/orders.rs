//! What the panel was last told, on its way to the thread that draws it.
//!
//! Only the last order matters. One that was not carried out when the next one comes is dropped, so
//! a slow screen makes the highlight skip a frame and never fall behind.

use std::sync::{Mutex, MutexGuard, PoisonError};

use audie_inplace::PanelFrame;
use audie_inplace::space::Physical;

use crate::host::Source;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Order {
    Show(PanelFrame<Physical>),
    /// The frame is the same: only its place among the windows may have changed.
    KeepAbove(Source),
    Hide,
}

#[derive(Default)]
pub(crate) struct Orders(Mutex<Option<Order>>);

impl Orders {
    /// Whether the thread has to be told. It is on its way already when an order was waiting.
    pub(crate) fn put(&self, order: Order) -> bool {
        let mut pending = self.lock();
        let idle = pending.is_none();
        // Showing puts it above too, and what is about to be hidden stays hidden.
        if idle || !matches!(order, Order::KeepAbove(_)) {
            *pending = Some(order);
        }
        idle
    }

    pub(crate) fn take(&self) -> Option<Order> {
        self.lock().take()
    }

    /// An order is whole or not there, also after a panic.
    fn lock(&self) -> MutexGuard<'_, Option<Order>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
