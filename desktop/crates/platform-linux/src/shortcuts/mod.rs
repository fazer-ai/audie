//! Shortcuts that work while another app is in focus.

pub(crate) mod accelerator;
pub(crate) mod custom;
pub(crate) mod held;
#[cfg(target_os = "linux")]
mod on_linux;

use accelerator::Accelerator;
#[cfg(target_os = "linux")]
pub use on_linux::{CustomShortcuts, PortalShortcuts};

/// What a shortcut does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    Read,
    ReadScreen,
    Dictate,
    /// The text goes through the AI before it is typed.
    DictateTidy,
    Pause,
    Cancel,
}

impl Action {
    pub const ALL: [Self; 6] = [
        Self::Read,
        Self::ReadScreen,
        Self::Dictate,
        Self::DictateTidy,
        Self::Pause,
        Self::Cancel,
    ];

    /// The argument the app runs with, for a shortcut that runs a command.
    #[must_use]
    pub fn argument(self) -> &'static str {
        match self {
            Self::Read => "--read",
            Self::ReadScreen => "--read-screen",
            Self::Dictate => "--dictate",
            Self::DictateTidy => "--dictate-tidy",
            Self::Pause => "--pause",
            Self::Cancel => "--cancel",
        }
    }

    pub(crate) fn id(self) -> &'static str {
        self.argument().trim_start_matches('-')
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|action| action.id() == id)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortcut {
    pub action: Action,
    /// What the system calls it on its screens, in the language of the person.
    pub label: String,
    pub keys: Accelerator,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ShortcutError {
    /// GNOME gives the keys to only one, so this one would do nothing.
    #[error("another shortcut has these keys")]
    Taken,
    /// The person closed the question of the system.
    #[error("the person did not allow it")]
    Refused,
    /// `detail` is for the log.
    #[error("the system failed: {detail}")]
    Failed { detail: String },
}

/// The keys of a shortcut went down or up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShortcutEvent {
    pub action: Action,
    pub pressed: bool,
}

/// A shortcut the system took. The person may have chosen other keys in the question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bound {
    pub action: Action,
    /// `None` when GNOME says them in a way this does not know.
    pub keys: Option<Accelerator>,
}

impl Bound {
    /// `trigger` is a sentence for the person, "Press <Control><Alt>d", with the keys at the end.
    pub(crate) fn told(action: Action, trigger: &str) -> Self {
        Self {
            action,
            keys: trigger
                .split_whitespace()
                .next_back()
                .and_then(|keys| Accelerator::from_gnome(keys).ok()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_are_found_in_what_gnome_tells_the_person() {
        let keys = |trigger| Bound::told(Action::Read, trigger).keys;
        let expected = "ctrl+alt+d".parse().ok();
        assert_eq!(keys("Press <Control><Alt>d"), expected);
        assert_eq!(keys("<Control><Alt>d"), expected);
        assert_eq!(keys(""), None);
    }
}
