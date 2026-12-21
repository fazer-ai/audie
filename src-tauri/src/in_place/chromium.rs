//! Chromium browsers and Electron apps: which apps they are, and when the
//! accessibility mode the highlight turns on in them is turned off again.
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
//! Platform-neutral: the macOS side does the queries (see `macos::web`).

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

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

/// After a reading ends, the mode stays on this long before it is turned
/// off: the next reading's selection, read just before the last one's end
/// reaches the highlight, may already be counting on it.
pub const RELEASE_GRACE: Duration = Duration::from_secs(3);

/// With no reading followed, a mode the highlight turned on is turned off
/// after this long since it was last asked for (a reading that never
/// started, such as one stopped while the voice loaded).
pub const IDLE_RELEASE: Duration = Duration::from_secs(60);

/// The apps whose mode the highlight turned on, by process, and when it is
/// due to turn them off.
#[derive(Debug, Default)]
pub struct Lease {
    held: HashMap<i32, Family>,
    /// When a selection in a held app was last read.
    asked: Option<Instant>,
    /// When the last reading ended.
    ended: Option<Instant>,
    /// Apps whose mode someone else turned off during this reading (a
    /// window manager does, around a resize): not asked again until the
    /// reading ends, and not ours to turn off.
    dropped: HashSet<i32>,
}

impl Lease {
    /// The highlight turned the mode on in `pid`.
    pub fn hold(&mut self, pid: i32, family: Family, now: Instant) {
        self.held.insert(pid, family);
        self.asked = Some(now);
    }

    /// A selection was read in `pid`, which already has the mode on.
    /// Whether the highlight is the one that turned it on.
    pub fn renew(&mut self, pid: i32, now: Instant) -> bool {
        let ours = self.held.contains_key(&pid);
        if ours {
            self.asked = Some(now);
        }
        ours
    }

    pub fn reading_ended(&mut self, now: Instant) {
        self.ended = Some(now);
        self.dropped.clear();
    }

    /// Someone else turned the mode of `pid` off while it was read: it is
    /// no longer the highlight's to turn off, and the rest of the reading
    /// does without it.
    pub fn dropped_by_other(&mut self, pid: i32) {
        self.held.remove(&pid);
        self.dropped.insert(pid);
    }

    /// Whether the mode of `pid` was turned off by someone else during this
    /// reading, so it is not turned on again.
    pub fn was_dropped(&self, pid: i32) -> bool {
        self.dropped.contains(&pid)
    }

    pub fn holds(&self, pid: i32) -> bool {
        self.held.contains_key(&pid)
    }

    /// When the apps held are due to be turned off, with no reading being
    /// followed. `None` when nothing is held.
    pub fn due(&self) -> Option<Instant> {
        if self.held.is_empty() {
            return None;
        }
        let idle = self.asked.map(|asked| asked + IDLE_RELEASE);
        // A reading that ended after the last selection was read releases
        // them sooner.
        let ended = self
            .ended
            .filter(|ended| self.asked.is_none_or(|asked| asked <= *ended))
            .map(|ended| ended + RELEASE_GRACE);
        match (ended, idle) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// Takes the apps to turn off now, with no reading being followed.
    pub fn take_due(&mut self, now: Instant) -> Vec<(i32, Family)> {
        if self.due().is_some_and(|due| now >= due) {
            self.take_all()
        } else {
            Vec::new()
        }
    }

    /// Takes every app held (the app is quitting).
    pub fn take_all(&mut self) -> Vec<(i32, Family)> {
        self.ended = None;
        self.held.drain().collect()
    }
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

    #[test]
    fn the_mode_is_turned_off_a_moment_after_the_reading_ends() {
        let t0 = Instant::now();
        let mut lease = Lease::default();
        assert_eq!(lease.due(), None);
        lease.hold(42, Family::Browser, t0);
        let end = t0 + Duration::from_secs(20);
        lease.reading_ended(end);
        assert_eq!(lease.due(), Some(end + RELEASE_GRACE));
        assert!(lease.take_due(end + Duration::from_secs(1)).is_empty());
        assert_eq!(
            lease.take_due(end + RELEASE_GRACE),
            vec![(42, Family::Browser)]
        );
        assert!(!lease.holds(42));
        assert_eq!(lease.due(), None);
    }

    #[test]
    fn a_selection_read_after_the_end_keeps_the_mode_for_its_reading() {
        let t0 = Instant::now();
        let mut lease = Lease::default();
        lease.hold(42, Family::Browser, t0);
        let end = t0 + Duration::from_secs(20);
        lease.reading_ended(end);
        // The next reading read its selection in the same app.
        assert!(lease.renew(42, end + Duration::from_secs(1)));
        assert!(lease.take_due(end + RELEASE_GRACE).is_empty());
        // Until that one ends.
        let next_end = end + Duration::from_secs(30);
        lease.reading_ended(next_end);
        assert_eq!(lease.take_due(next_end + RELEASE_GRACE).len(), 1);
    }

    #[test]
    fn a_reading_that_never_starts_releases_the_mode_when_idle() {
        let t0 = Instant::now();
        let mut lease = Lease::default();
        lease.hold(7, Family::Electron, t0);
        assert_eq!(lease.due(), Some(t0 + IDLE_RELEASE));
        assert!(lease.take_due(t0 + Duration::from_secs(59)).is_empty());
        assert_eq!(
            lease.take_due(t0 + IDLE_RELEASE),
            vec![(7, Family::Electron)]
        );
    }

    #[test]
    fn a_mode_someone_else_turned_off_is_not_asked_again_nor_turned_off() {
        let t0 = Instant::now();
        let mut lease = Lease::default();
        lease.hold(42, Family::Browser, t0);
        // A window manager set the attribute to 0 around a resize.
        lease.dropped_by_other(42);
        assert!(!lease.holds(42));
        assert!(lease.was_dropped(42));
        assert!(!lease.renew(42, t0));
        let end = t0 + Duration::from_secs(5);
        lease.reading_ended(end);
        assert!(lease.take_due(end + IDLE_RELEASE).is_empty());
        // The next reading may ask for it again.
        assert!(!lease.was_dropped(42));
    }

    #[test]
    fn an_app_the_highlight_did_not_turn_on_is_never_ours() {
        let mut lease = Lease::default();
        assert!(!lease.renew(9, Instant::now()));
        assert!(lease.take_all().is_empty());
    }
}
