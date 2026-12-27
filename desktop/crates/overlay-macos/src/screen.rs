//! Which screen the bar is on: the one with the pointer when it appears, and the same until it goes
//! away.

/// A screen by the number the system gives it, and the pixels a point has on it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Display {
    pub id: u32,
    pub scale: f64,
}

/// What is asked of the system. From any thread.
pub(crate) trait Screens {
    fn with_pointer(&self) -> Display;
    /// The screen as it is now, or `None` if it was unplugged.
    fn still_there(&self, id: u32) -> Option<Display>;
}

/// The screen chosen, `up` once a picture went to it.
#[derive(Debug, Default)]
pub(crate) struct Choice {
    display: Option<Display>,
    up: bool,
}

impl Choice {
    /// Where the bar goes next. Asked while it is hidden, it follows the pointer.
    pub(crate) fn display(&mut self, screens: &impl Screens) -> Display {
        let same = self
            .display
            .filter(|_| self.up)
            .and_then(|display| screens.still_there(display.id));
        *self
            .display
            .insert(same.unwrap_or_else(|| screens.with_pointer()))
    }

    /// The screen for a picture, which was drawn at the scale asked before.
    pub(crate) fn keep(&mut self, screens: &impl Screens) -> Display {
        self.up = true;
        *self.display.get_or_insert_with(|| screens.with_pointer())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    const LAPTOP: Display = Display { id: 1, scale: 2.0 };
    const MONITOR: Display = Display { id: 2, scale: 1.0 };

    struct Desk {
        plugged: RefCell<Vec<Display>>,
        pointer: RefCell<Display>,
    }

    impl Screens for Desk {
        fn with_pointer(&self) -> Display {
            *self.pointer.borrow()
        }

        fn still_there(&self, id: u32) -> Option<Display> {
            self.plugged
                .borrow()
                .iter()
                .copied()
                .find(|display| display.id == id)
        }
    }

    fn desk() -> Desk {
        Desk {
            plugged: RefCell::new(vec![LAPTOP, MONITOR]),
            pointer: RefCell::new(MONITOR),
        }
    }

    #[test]
    fn a_hidden_bar_follows_the_pointer_and_one_that_is_up_stays() {
        let desk = desk();
        let mut choice = Choice::default();
        assert_eq!(choice.display(&desk), MONITOR);
        *desk.pointer.borrow_mut() = LAPTOP;
        assert_eq!(choice.display(&desk), LAPTOP);
        assert_eq!(choice.keep(&desk), LAPTOP);
        *desk.pointer.borrow_mut() = MONITOR;
        assert_eq!(choice.display(&desk), LAPTOP);
        assert_eq!(choice.keep(&desk), LAPTOP);
    }

    #[test]
    fn a_picture_goes_where_its_scale_came_from() {
        let desk = desk();
        let mut choice = Choice::default();
        let scale = choice.display(&desk).scale;
        *desk.pointer.borrow_mut() = LAPTOP;
        assert_eq!(choice.keep(&desk).scale, scale);
    }

    #[test]
    fn a_screen_that_was_unplugged_is_left() {
        let desk = desk();
        let mut choice = Choice::default();
        choice.keep(&desk);
        desk.plugged
            .borrow_mut()
            .retain(|display| *display != MONITOR);
        *desk.pointer.borrow_mut() = LAPTOP;
        assert_eq!(choice.display(&desk), LAPTOP);
    }

    #[test]
    fn a_new_scale_of_the_same_screen_is_seen() {
        let desk = desk();
        let mut choice = Choice::default();
        choice.keep(&desk);
        desk.plugged.borrow_mut()[1].scale = 1.5;
        assert_eq!(choice.display(&desk).scale, 1.5);
    }
}
