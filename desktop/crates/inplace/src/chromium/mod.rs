//! Chromium browsers and Electron apps on macOS: which apps they are, and when
//! the accessibility mode the highlight turns on in them is turned off again.
//!
//! Chromium gives the rectangle of a word only in its complete accessibility
//! mode (the one a screen reader gets). The highlight asks for it while it
//! reads from such an app: `AXEnhancedUserInterface` on a Chromium browser,
//! which Chromium applies after about two seconds (three on a heavy page),
//! `AXManualAccessibility` on an Electron app, applied at once. The mode is
//! the whole app's, and makes heavy pages slower, so it is turned off again
//! after the reading, and only when the highlight turned it on: another
//! assistive app that asked for it keeps it.
//!
//! The rules are here and the macOS backend does the queries, as a
//! [`ModeSwitch`].

mod lease;

pub use lease::{IDLE_RELEASE, Lease, ModeSwitch, RELEASE_ATTEMPTS, RELEASE_GRACE, Requested};

/// Which kind of Chromium app, and so which attribute turns its complete
/// accessibility mode on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// A Chromium browser: Chrome, Edge, Brave, Arc, Vivaldi, Opera.
    Browser,
    /// An app built on Electron.
    Electron,
}

impl Family {
    pub fn attribute(self) -> &'static str {
        match self {
            Family::Browser => "AXEnhancedUserInterface",
            Family::Electron => "AXManualAccessibility",
        }
    }
}

/// Bundle identifiers of the Chromium browsers, each also with its channels
/// (`com.google.Chrome.canary`, `com.microsoft.edgemac.Beta`).
const BROWSERS: &[&str] = &[
    "com.google.Chrome",
    "org.chromium.Chromium",
    "com.microsoft.edgemac",
    "com.brave.Browser",
    "company.thebrowser.Browser",
    "com.vivaldi.Vivaldi",
    "com.operasoftware.Opera",
    "com.operasoftware.OperaGX",
];

/// The family of an app from its bundle identifier, and whether its bundle
/// holds the Electron framework (an Electron app keeps its own identifier).
pub fn family_of(bundle_id: Option<&str>, electron: bool) -> Option<Family> {
    if electron {
        return Some(Family::Electron);
    }
    let id = bundle_id?;
    BROWSERS
        .iter()
        .any(|b| {
            id.eq_ignore_ascii_case(b)
                || id
                    .get(..b.len())
                    .is_some_and(|head| head.eq_ignore_ascii_case(b))
                    && id[b.len()..].starts_with('.')
        })
        .then_some(Family::Browser)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chromium_browsers_and_their_channels_are_recognized() {
        for id in [
            "com.google.Chrome",
            "com.google.Chrome.canary",
            "com.google.Chrome.beta",
            "org.chromium.Chromium",
            "com.microsoft.edgemac",
            "com.microsoft.edgemac.Dev",
            "com.brave.Browser",
            "com.brave.Browser.nightly",
            "company.thebrowser.Browser",
            "com.vivaldi.Vivaldi",
            "com.operasoftware.Opera",
            "com.operasoftware.OperaGX",
        ] {
            assert_eq!(family_of(Some(id), false), Some(Family::Browser), "{id}");
        }
    }

    #[test]
    fn other_apps_are_not_chromium_and_electron_wins_over_the_identifier() {
        for id in [
            "com.apple.Safari",
            "com.apple.TextEdit",
            "com.google.Chromebook",
            "org.mozilla.firefox",
        ] {
            assert_eq!(family_of(Some(id), false), None, "{id}");
        }
        assert_eq!(family_of(None, false), None);
        assert_eq!(
            family_of(Some("com.microsoft.VSCode"), true),
            Some(Family::Electron)
        );
        assert_eq!(family_of(None, true), Some(Family::Electron));
        assert_eq!(Family::Browser.attribute(), "AXEnhancedUserInterface");
        assert_eq!(Family::Electron.attribute(), "AXManualAccessibility");
    }
}
