use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::{Action, ShortcutEvent};

/// GNOME says that the keys were pressed again and again while they are down, the way a letter
/// repeats, and lets the person choose up to two seconds for the first repetition. A press later
/// than this is a new one, whose release was never told.
const LONGEST_PAUSE: Duration = Duration::from_secs(3);

/// The shortcuts whose keys are down, and when that was last said.
#[derive(Default)]
pub(crate) struct Held(HashMap<Action, Instant>);

impl Held {
    /// Whether something changed, and it is not the keys repeating.
    pub(crate) fn changes(&mut self, event: ShortcutEvent, now: Instant) -> bool {
        if !event.pressed {
            return self.0.remove(&event.action).is_some();
        }
        self.0
            .insert(event.action, now)
            .is_none_or(|last| now.saturating_duration_since(last) > LONGEST_PAUSE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_that_stay_down_are_pressed_once() {
        let mut held = Held::default();
        let start = Instant::now();
        let mut at = |millis, action, pressed| {
            let now = start + Duration::from_millis(millis);
            held.changes(ShortcutEvent { action, pressed }, now)
        };
        assert!(at(0, Action::Dictate, true));
        // The first repetition is the late one, and the hold can be as long as the person likes.
        for millis in (2000..9000).step_by(30) {
            assert!(!at(millis, Action::Dictate, true), "{millis}");
        }
        assert!(at(9000, Action::Read, true));
        assert!(at(9010, Action::Dictate, false));
        assert!(!at(9011, Action::Dictate, false));
        assert!(at(9020, Action::Dictate, true));
    }

    #[test]
    fn a_release_that_never_came_does_not_silence_the_shortcut() {
        let mut held = Held::default();
        let start = Instant::now();
        let press = ShortcutEvent {
            action: Action::Read,
            pressed: true,
        };
        assert!(held.changes(press, start));
        assert!(held.changes(press, start + Duration::from_secs(4)));
    }
}
