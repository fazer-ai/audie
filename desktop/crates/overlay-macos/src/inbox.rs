//! What waits for the main thread: the last order only, since a picture is good for nothing once
//! there is another one.

use std::sync::{Mutex, PoisonError};

use audie_overlay::{Control, Picture, Spot};

use crate::screen::Display;

#[derive(Debug, PartialEq)]
pub(crate) enum Order {
    Show {
        picture: Picture,
        controls: Vec<Control>,
        spot: Spot,
        display: Display,
    },
    Hide,
}

#[derive(Default)]
pub(crate) struct Inbox(Mutex<Option<Order>>);

impl Inbox {
    /// Whether the inbox was empty, so that the main thread has to be called.
    pub(crate) fn put(&self, order: Order) -> bool {
        let mut waiting = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        waiting.replace(order).is_none()
    }

    pub(crate) fn take(&self) -> Option<Order> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(width: u32) -> Order {
        Order::Show {
            picture: Picture {
                width,
                height: 1,
                pixels: vec![0; width as usize * 4],
            },
            controls: Vec::new(),
            spot: Spot::BOTTOM,
            display: Display { id: 1, scale: 2.0 },
        }
    }

    #[test]
    fn a_late_main_thread_is_called_once_and_gets_the_last_order() {
        let inbox = Inbox::default();
        assert!(inbox.put(show(1)));
        assert!(!inbox.put(show(2)));
        assert_eq!(inbox.take(), Some(show(2)));
        assert_eq!(inbox.take(), None);
        assert!(inbox.put(show(3)));
        assert!(!inbox.put(Order::Hide));
        assert_eq!(inbox.take(), Some(Order::Hide));
    }
}
