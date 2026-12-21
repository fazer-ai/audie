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
    /// How many times turning off each app's mode has failed in a row.
    failed_releases: HashMap<i32, u32>,
}

/// How many times turning an app's mode off is tried before giving up.
pub const RELEASE_ATTEMPTS: u32 = 3;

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
        // them a moment after its end, however long it lasted. The idle
        // deadline is only for a selection whose reading never started.
        let ended = self
            .ended
            .filter(|ended| self.asked.is_none_or(|asked| asked <= *ended))
            .map(|ended| ended + RELEASE_GRACE);
        ended.or(idle)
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

    /// Turning `pid`'s mode off did not take (the app was busy): it is held
    /// again and tried after another grace, up to [`RELEASE_ATTEMPTS`]
    /// times in all. Whether it will be tried again.
    pub fn release_failed(&mut self, pid: i32, family: Family, now: Instant) -> bool {
        let failures = self.failed_releases.entry(pid).or_insert(0);
        *failures += 1;
        if *failures >= RELEASE_ATTEMPTS {
            self.failed_releases.remove(&pid);
            return false;
        }
        self.held.insert(pid, family);
        self.asked = Some(self.asked.map_or(now, |asked| asked.min(now)));
        self.ended = Some(now);
        true
    }

    /// Turning `pid`'s mode off took.
    pub fn released(&mut self, pid: i32) {
        self.failed_releases.remove(&pid);
    }

    /// A selection is read in `pid`: turns its complete mode on through
    /// `switch`, unless the highlight already holds it, someone else turned
    /// it off during this reading, or it is on already (then it is not the
    /// highlight's).
    pub fn request(
        &mut self,
        pid: i32,
        family: Family,
        now: Instant,
        switch: &impl ModeSwitch,
    ) -> Requested {
        if self.renew(pid, now) {
            return Requested::Renewed;
        }
        if self.was_dropped(pid) {
            return Requested::LeftOff;
        }
        match switch.is_on(pid, family) {
            None => return Requested::Failed,
            Some(true) => return Requested::AlreadyOn,
            Some(false) => {}
        }
        if switch.turn_on(pid, family) {
            self.hold(pid, family, now);
            Requested::TurnedOn
        } else {
            Requested::Failed
        }
    }

    /// The page in `pid` stopped giving word rectangles. When the highlight
    /// held its mode and the mode now reads as off, someone else turned it
    /// off: it is no longer the highlight's, and it is not asked for again
    /// in this reading. Whether that is what happened.
    pub fn rectangles_lost(&mut self, pid: i32, family: Family, switch: &impl ModeSwitch) -> bool {
        if !self.holds(pid) || switch.is_on(pid, family) != Some(false) {
            return false;
        }
        self.dropped_by_other(pid);
        true
    }
}

/// The app's side of the mode: the Accessibility calls, kept apart so the
/// ownership rules are tested without a running app.
pub trait ModeSwitch {
    /// Whether the family's attribute reads as on in `pid`. `None` when the
    /// app could not be asked.
    fn is_on(&self, pid: i32, family: Family) -> Option<bool>;
    /// Sets the family's attribute on in `pid`. Whether the app took it.
    fn turn_on(&self, pid: i32, family: Family) -> bool;
}

/// What [`Lease::request`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Requested {
    /// The highlight already holds the mode.
    Renewed,
    /// Someone else turned it off during this reading: left off.
    LeftOff,
    /// It was on already, so it is someone else's.
    AlreadyOn,
    /// The highlight turned it on, and turns it off later.
    TurnedOn,
    /// The app could not be asked, or did not take it.
    Failed,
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
    fn a_long_reading_keeps_the_grace_after_its_end() {
        let t0 = Instant::now();
        let mut lease = Lease::default();
        lease.hold(42, Family::Browser, t0);
        let end = t0 + IDLE_RELEASE + Duration::from_secs(30);
        lease.reading_ended(end);
        assert_eq!(lease.due(), Some(end + RELEASE_GRACE));
        assert!(lease.take_due(end).is_empty());
    }

    #[test]
    fn a_release_that_does_not_take_is_tried_again_a_few_times() {
        let t0 = Instant::now();
        let mut lease = Lease::default();
        lease.hold(42, Family::Browser, t0);
        lease.reading_ended(t0);
        let mut now = t0 + RELEASE_GRACE;
        for _ in 1..RELEASE_ATTEMPTS {
            assert_eq!(lease.take_due(now), vec![(42, Family::Browser)]);
            assert!(lease.release_failed(42, Family::Browser, now));
            assert!(lease.holds(42));
            assert_eq!(lease.due(), Some(now + RELEASE_GRACE));
            now += RELEASE_GRACE;
        }
        assert_eq!(lease.take_due(now), vec![(42, Family::Browser)]);
        assert!(!lease.release_failed(42, Family::Browser, now));
        assert!(!lease.holds(42));
        assert_eq!(lease.due(), None);
    }

    #[test]
    fn a_release_that_takes_resets_the_attempts() {
        let t0 = Instant::now();
        let mut lease = Lease::default();
        lease.hold(42, Family::Browser, t0);
        assert!(lease.release_failed(42, Family::Browser, t0));
        lease.released(42);
        for _ in 1..RELEASE_ATTEMPTS {
            assert!(lease.release_failed(42, Family::Browser, t0));
        }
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

    /// An app whose attribute is a plain value, counting the writes.
    struct FakeApp {
        on: std::cell::Cell<Option<bool>>,
        takes: bool,
        writes: std::cell::Cell<u32>,
    }

    impl FakeApp {
        fn new(on: Option<bool>) -> Self {
            Self {
                on: std::cell::Cell::new(on),
                takes: true,
                writes: std::cell::Cell::new(0),
            }
        }
    }

    impl ModeSwitch for FakeApp {
        fn is_on(&self, _pid: i32, _family: Family) -> Option<bool> {
            self.on.get()
        }
        fn turn_on(&self, _pid: i32, _family: Family) -> bool {
            self.writes.set(self.writes.get() + 1);
            if self.takes {
                self.on.set(Some(true));
            }
            self.takes
        }
    }

    #[test]
    fn the_mode_is_turned_on_once_and_held_only_when_it_was_off() {
        let t0 = Instant::now();
        let mut lease = Lease::default();
        let app = FakeApp::new(Some(false));
        assert_eq!(
            lease.request(42, Family::Browser, t0, &app),
            Requested::TurnedOn
        );
        assert!(lease.holds(42));
        // The next selection in the same app does not write again.
        assert_eq!(
            lease.request(42, Family::Browser, t0, &app),
            Requested::Renewed
        );
        assert_eq!(app.writes.get(), 1);
    }

    #[test]
    fn a_mode_already_on_is_someone_elses_and_never_written() {
        let t0 = Instant::now();
        let mut lease = Lease::default();
        let screen_reader = FakeApp::new(Some(true));
        assert_eq!(
            lease.request(42, Family::Browser, t0, &screen_reader),
            Requested::AlreadyOn
        );
        assert_eq!(screen_reader.writes.get(), 0);
        assert!(!lease.holds(42));
        lease.reading_ended(t0);
        assert!(lease.take_all().is_empty());
    }

    #[test]
    fn an_app_that_cannot_be_asked_or_refuses_is_not_held() {
        let t0 = Instant::now();
        let mut lease = Lease::default();
        let gone = FakeApp::new(None);
        assert_eq!(
            lease.request(7, Family::Electron, t0, &gone),
            Requested::Failed
        );
        assert_eq!(gone.writes.get(), 0);
        let mut refuses = FakeApp::new(Some(false));
        refuses.takes = false;
        assert_eq!(
            lease.request(7, Family::Electron, t0, &refuses),
            Requested::Failed
        );
        assert!(!lease.holds(7));
    }

    #[test]
    fn rectangles_lost_with_the_mode_turned_off_drop_it_for_the_reading() {
        let t0 = Instant::now();
        let mut lease = Lease::default();
        let app = FakeApp::new(Some(false));
        lease.request(42, Family::Browser, t0, &app);
        // Rectangles went empty while the mode is still on (a reflow): kept.
        assert!(!lease.rectangles_lost(42, Family::Browser, &app));
        assert!(lease.holds(42));
        // A window manager set it to 0.
        app.on.set(Some(false));
        assert!(lease.rectangles_lost(42, Family::Browser, &app));
        assert!(!lease.holds(42));
        // Not turned on again for the rest of the reading.
        assert_eq!(
            lease.request(42, Family::Browser, t0, &app),
            Requested::LeftOff
        );
        assert_eq!(app.writes.get(), 1);
        // Nor turned off at the end: it is not ours anymore.
        lease.reading_ended(t0);
        assert!(lease.take_all().is_empty());
        // The next reading asks again.
        assert_eq!(
            lease.request(42, Family::Browser, t0, &app),
            Requested::TurnedOn
        );
    }

    #[test]
    fn rectangles_lost_in_an_app_not_held_change_nothing() {
        let mut lease = Lease::default();
        let app = FakeApp::new(Some(false));
        assert!(!lease.rectangles_lost(9, Family::Browser, &app));
        assert!(!lease.was_dropped(9));
    }

    #[test]
    fn an_app_the_highlight_did_not_turn_on_is_never_ours() {
        let mut lease = Lease::default();
        assert!(!lease.renew(9, Instant::now()));
        assert!(lease.take_all().is_empty());
    }
}
