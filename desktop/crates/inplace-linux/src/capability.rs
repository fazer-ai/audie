//! Whether the highlight can be drawn on this desktop.

use audie_inplace::Capability;
use audie_inplace::capability::{Reason, Step};

/// What the answer is decided from.
#[derive(Debug, Clone)]
pub(crate) struct Facts {
    /// `XDG_CURRENT_DESKTOP`.
    pub(crate) desktop: String,
    /// There is an X server the marker can be drawn on.
    pub(crate) overlay: bool,
    /// There is a bus where apps describe themselves.
    pub(crate) accessible: bool,
    /// The switch browsers wait for is on.
    pub(crate) support_on: bool,
}

impl Facts {
    pub(crate) fn capability(&self) -> Capability {
        if !self.desktop.split(':').any(|name| name == "GNOME") {
            Capability::Impossible(Reason::UnknownDesktop)
        } else if !self.overlay {
            Capability::Impossible(Reason::NoOverlayWindow)
        } else if !self.accessible {
            Capability::Impossible(Reason::NoAccessibility)
        } else if !self.support_on {
            Capability::NeedsUser(Step::AccessibilitySupport)
        } else {
            Capability::Works
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ubuntu() -> Facts {
        Facts {
            desktop: "ubuntu:GNOME".into(),
            overlay: true,
            accessible: true,
            support_on: true,
        }
    }

    #[test]
    fn ubuntu_works_once_the_user_turns_accessibility_on() {
        assert_eq!(ubuntu().capability(), Capability::Works);
        let off = Facts {
            support_on: false,
            ..ubuntu()
        };
        assert_eq!(
            off.capability(),
            Capability::NeedsUser(Step::AccessibilitySupport)
        );
    }

    #[test]
    fn what_no_step_of_the_user_fixes_comes_first() {
        let broken = Facts {
            overlay: false,
            support_on: false,
            ..ubuntu()
        };
        assert_eq!(
            broken.capability(),
            Capability::Impossible(Reason::NoOverlayWindow)
        );
        let silent = Facts {
            accessible: false,
            support_on: false,
            ..ubuntu()
        };
        assert_eq!(
            silent.capability(),
            Capability::Impossible(Reason::NoAccessibility)
        );
        for desktop in ["KDE", "", "GNOME-Classic"] {
            let other = Facts {
                desktop: desktop.into(),
                ..ubuntu()
            };
            assert_eq!(
                other.capability(),
                Capability::Impossible(Reason::UnknownDesktop)
            );
        }
    }
}
