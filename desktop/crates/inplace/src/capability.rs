//! Whether the highlight can be drawn on this system, for the settings screen.

/// What the highlight can do here. Only a system backend knows, and the answer
/// may change while the app runs (the user turns a permission on).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Capability {
    Works,
    /// It works once the user turns something on. The app never does it for
    /// them: the setting is the system's and outlives the app.
    NeedsUser(Step),
    /// Nothing the user does makes it work here.
    Impossible(Reason),
}

/// What the user has to turn on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The permission to read and control other apps (macOS).
    AccessibilityPermission,
    /// The switch that makes apps describe their text to other programs
    /// (GNOME). An app already open may have to be opened again.
    AccessibilitySupport,
}

/// Why the highlight cannot be drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// The desktop is not one the highlight knows.
    UnknownDesktop,
    /// The session has no XWayland, or it is not ready to be drawn on.
    NoOverlayWindow,
    /// The system does not answer about the text of other apps.
    NoAccessibility,
}

impl Capability {
    /// The stable code the UI looks the sentence up by.
    pub fn code(self) -> &'static str {
        match self {
            Self::Works => "works",
            Self::NeedsUser(Step::AccessibilityPermission) => "needs_accessibility_permission",
            Self::NeedsUser(Step::AccessibilitySupport) => "needs_accessibility_support",
            Self::Impossible(Reason::UnknownDesktop) => "unknown_desktop",
            Self::Impossible(Reason::NoOverlayWindow) => "no_overlay_window",
            Self::Impossible(Reason::NoAccessibility) => "no_accessibility",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_answer_has_a_code_of_its_own() {
        let codes = [
            Capability::Works,
            Capability::NeedsUser(Step::AccessibilityPermission),
            Capability::NeedsUser(Step::AccessibilitySupport),
            Capability::Impossible(Reason::UnknownDesktop),
            Capability::Impossible(Reason::NoOverlayWindow),
            Capability::Impossible(Reason::NoAccessibility),
        ]
        .map(Capability::code);
        for (i, code) in codes.iter().enumerate() {
            assert!(!codes[..i].contains(code), "{code}");
        }
    }
}
