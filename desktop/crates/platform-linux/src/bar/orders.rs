//! What the thread of the window has to do next.

use std::sync::{Condvar, Mutex, PoisonError};

use audie_overlay::{Control, Spot};

use super::image::Image;

pub(crate) enum Order {
    Show {
        image: Image,
        controls: Vec<Control>,
        spot: Spot,
    },
    Hide,
}

#[derive(Default)]
pub(crate) struct Orders {
    /// Only the last one counts: a picture that is not up yet when the next comes is not drawn.
    pub(crate) next: Option<Order>,
    pub(crate) screens_changed: bool,
    pub(crate) close: bool,
}

/// Whoever writes never waits for the screen.
#[derive(Default)]
pub(crate) struct Mailbox {
    orders: Mutex<Orders>,
    arrived: Condvar,
}

impl Mailbox {
    pub(crate) fn write(&self, change: impl FnOnce(&mut Orders)) {
        change(&mut self.orders.lock().unwrap_or_else(PoisonError::into_inner));
        self.arrived.notify_one();
    }

    /// Waits until there is something.
    pub(crate) fn take(&self) -> Orders {
        let mut orders = self
            .arrived
            .wait_while(
                self.orders.lock().unwrap_or_else(PoisonError::into_inner),
                |orders| orders.next.is_none() && !orders.screens_changed && !orders.close,
            )
            .unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut orders)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_order_wins_and_the_rest_is_not_lost() {
        let mailbox = Mailbox::default();
        mailbox.write(|orders| orders.screens_changed = true);
        mailbox.write(|orders| orders.next = Some(Order::Hide));
        let image = Image {
            width: 1,
            height: 1,
            pixels: vec![0; 4],
            solid: Vec::new(),
        };
        mailbox.write(|orders| {
            orders.next = Some(Order::Show {
                image,
                controls: Vec::new(),
                spot: Spot::TOP,
            });
        });
        let orders = mailbox.take();
        assert!(orders.screens_changed);
        assert!(!orders.close);
        assert!(matches!(orders.next, Some(Order::Show { .. })));

        // Each of them is enough to wake the thread.
        mailbox.write(|orders| orders.screens_changed = true);
        assert!(mailbox.take().next.is_none());
        mailbox.write(|orders| orders.close = true);
        let orders = mailbox.take();
        assert!(orders.close && orders.next.is_none() && !orders.screens_changed);
    }
}
