//! Real key edges told apart from auto-repeat.

use std::time::{Duration, Instant};

use crate::Shortcut;

/// How long a release waits before it counts. X11 repeats a held key as release and press pairs a
/// few milliseconds apart, and nobody lets go and presses again this fast.
pub const RELEASE_GRACE: Duration = Duration::from_millis(50);

/// How long a key is believed to be down without a sign of it. It is longer than the slowest first
/// repeat a system allows (about 2 s), so a held key is never taken for a new press.
pub const LOST_RELEASE: Duration = Duration::from_millis(2500);

#[derive(Debug, Default, Clone, Copy)]
enum Key {
    #[default]
    Untouched,
    Down {
        last_edge: Instant,
    },
    Up {
        released_at: Instant,
    },
}

/// The last known position of each key that repeats.
#[derive(Debug, Default)]
pub(crate) struct Keys {
    dictate: Key,
    read: Key,
    read_screen: Key,
    pause: Key,
}

impl Keys {
    /// Records a key going down. Returns whether the user pressed it, and not auto-repeat.
    pub(crate) fn press(&mut self, shortcut: Shortcut, at: Instant) -> bool {
        let Some(key) = self.key(shortcut) else {
            return true;
        };
        let is_repeat = match *key {
            Key::Untouched => false,
            Key::Down { last_edge } => at.saturating_duration_since(last_edge) < LOST_RELEASE,
            Key::Up { released_at } => at.saturating_duration_since(released_at) < RELEASE_GRACE,
        };
        *key = Key::Down { last_edge: at };
        !is_repeat
    }

    pub(crate) fn release(&mut self, shortcut: Shortcut, at: Instant) {
        // The first release is the real one: a second would make the hold look longer.
        if let Some(key) = self.key(shortcut)
            && !matches!(key, Key::Up { .. })
        {
            *key = Key::Up { released_at: at };
        }
    }

    /// When the dictation key went up, if it is up.
    pub(crate) fn dictate_released_at(&self) -> Option<Instant> {
        match self.dictate {
            Key::Up { released_at } => Some(released_at),
            Key::Untouched | Key::Down { .. } => None,
        }
    }

    pub(crate) fn forget(&mut self) {
        *self = Self::default();
    }

    /// Cancel is not tracked. It is usually bound only while something is active, so its release
    /// gets lost, and a cancel taken for auto-repeat would be a cancel that does not work.
    fn key(&mut self, shortcut: Shortcut) -> Option<&mut Key> {
        match shortcut {
            Shortcut::Dictate => Some(&mut self.dictate),
            Shortcut::Read => Some(&mut self.read),
            Shortcut::ReadScreen => Some(&mut self.read_screen),
            Shortcut::Pause => Some(&mut self.pause),
            Shortcut::Cancel => None,
        }
    }
}
