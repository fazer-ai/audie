//! What the guide says at each moment.

use audie_platform::Access;

use crate::trail::{Sheet, Stop, Trail};

/// What is asked, by how macOS gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Accessibility from macOS 27.3 on: for the whole Mac or app by app, over several screens.
    AccessibilityByApp,
    /// Accessibility before that: one switch in a list.
    Accessibility,
    Microphone,
    Screen,
}

/// A sentence of the guide. The app has the words, in the language of the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    AccessibilityTitle,
    MicrophoneTitle,
    ScreenTitle,
    Add,
    Pick,
    WholeMac,
    Confirm,
    EachApp,
    OpenApp,
    Widen,
    SwitchOn,
    Reopen,
    ChoseSome,
    OnlySome,
    Promise,
    WrongAdd,
    Done,
    DoneSome,
    DoneMicrophone,
    DoneScreen,
    Cancel,
    Close,
}

impl Line {
    pub const ALL: [Self; 22] = [
        Self::AccessibilityTitle,
        Self::MicrophoneTitle,
        Self::ScreenTitle,
        Self::Add,
        Self::Pick,
        Self::WholeMac,
        Self::Confirm,
        Self::EachApp,
        Self::OpenApp,
        Self::Widen,
        Self::SwitchOn,
        Self::Reopen,
        Self::ChoseSome,
        Self::OnlySome,
        Self::Promise,
        Self::WrongAdd,
        Self::Done,
        Self::DoneSome,
        Self::DoneMicrophone,
        Self::DoneScreen,
        Self::Cancel,
        Self::Close,
    ];

    /// Its name in the catalogs.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::AccessibilityTitle => "accessibilityTitle",
            Self::MicrophoneTitle => "microphoneTitle",
            Self::ScreenTitle => "screenTitle",
            Self::Add => "add",
            Self::Pick => "pick",
            Self::WholeMac => "wholeMac",
            Self::Confirm => "confirm",
            Self::EachApp => "eachApp",
            Self::OpenApp => "openApp",
            Self::Widen => "widen",
            Self::SwitchOn => "switchOn",
            Self::Reopen => "reopen",
            Self::ChoseSome => "choseSome",
            Self::OnlySome => "onlySome",
            Self::Promise => "promise",
            Self::WrongAdd => "wrongAdd",
            Self::Done => "done",
            Self::DoneSome => "doneSome",
            Self::DoneMicrophone => "doneMicrophone",
            Self::DoneScreen => "doneScreen",
            Self::Cancel => "cancel",
            Self::Close => "close",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    /// The person took a way that does not get there.
    Warning,
    Done,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub title: Line,
    pub steps: Vec<Line>,
    /// The step the person is at. Past the last one when it is done.
    pub now: usize,
    pub note: Option<(Line, Tone)>,
    pub button: Line,
}

/// Follows the person until the permission is given.
#[derive(Debug, Clone)]
pub struct Guide {
    kind: Kind,
    before: Access,
    trail: Trail,
    given: Option<Access>,
}

impl Guide {
    #[must_use]
    pub fn new(kind: Kind, access: Access) -> Self {
        Self {
            kind,
            before: access,
            trail: Trail::new(access == Access::Limited),
            given: None,
        }
    }

    /// `sheets` are the windows over the main one of the settings.
    pub fn look(&mut self, sheets: &[Sheet], access: Access) {
        self.trail.see(sheets, access == Access::Limited);
        let is_given = match access {
            Access::Full | Access::NotNeeded => true,
            // The person may be in the middle of the list of apps.
            Access::Limited => self.before != Access::Limited && self.trail.stop == Stop::List,
            Access::Denied | Access::NotAsked => false,
        };
        self.given = is_given.then_some(access);
    }

    #[must_use]
    pub fn is_done(&self) -> bool {
        self.given.is_some()
    }

    #[must_use]
    pub fn page(&self) -> Page {
        let (steps, now, note) = self.steps();
        let title = match self.kind {
            Kind::Microphone => Line::MicrophoneTitle,
            Kind::Screen => Line::ScreenTitle,
            Kind::Accessibility | Kind::AccessibilityByApp => Line::AccessibilityTitle,
        };
        match self.given {
            Some(access) => {
                let line = match (self.kind, access) {
                    (Kind::Microphone, _) => Line::DoneMicrophone,
                    (Kind::Screen, _) => Line::DoneScreen,
                    (_, Access::Limited) => Line::DoneSome,
                    _ => Line::Done,
                };
                Page {
                    title,
                    now: steps.len(),
                    steps,
                    note: Some((line, Tone::Done)),
                    button: Line::Close,
                }
            }
            None => Page {
                title,
                steps,
                now,
                note,
                button: Line::Cancel,
            },
        }
    }

    fn steps(&self) -> (Vec<Line>, usize, Option<(Line, Tone)>) {
        let stop = self.trail.stop;
        match self.kind {
            Kind::Microphone | Kind::Screen => (vec![Line::SwitchOn, Line::Reopen], 0, None),
            Kind::Accessibility => (vec![Line::SwitchOn], 0, Some((Line::Promise, Tone::Plain))),
            Kind::AccessibilityByApp if self.trail.is_listed => {
                let wrong = matches!(stop, Stop::Picker | Stop::Reach | Stop::WholeMac);
                (
                    vec![Line::OpenApp, Line::Widen],
                    usize::from(stop == Stop::Apps),
                    wrong.then_some((Line::WrongAdd, Tone::Warning)),
                )
            }
            Kind::AccessibilityByApp => {
                let (choice, last) = if stop == Stop::Apps {
                    (Line::ChoseSome, Line::EachApp)
                } else {
                    (Line::WholeMac, Line::Confirm)
                };
                let (now, note) = match stop {
                    Stop::List => (0, Some(Line::Promise)),
                    Stop::Menu | Stop::Picker => (1, Some(Line::Promise)),
                    Stop::Reach => (2, Some(Line::OnlySome)),
                    Stop::WholeMac => (3, Some(Line::Promise)),
                    Stop::Apps => (3, None),
                };
                (
                    vec![Line::Add, Line::Pick, choice, last],
                    now,
                    note.map(|line| (line, Tone::Plain)),
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REACH: Sheet = sheet(540.0, 420.0);
    const WHOLE_MAC: Sheet = sheet(540.0, 760.0);
    const APPS: Sheet = sheet(460.0, 391.0);

    const fn sheet(width: f64, height: f64) -> Sheet {
        Sheet {
            width,
            height,
            layer: 0,
        }
    }

    fn at(guide: &Guide) -> Line {
        let page = guide.page();
        page.steps[page.now]
    }

    fn settle(guide: &mut Guide, access: Access) {
        for _ in 0..5 {
            guide.look(&[], access);
        }
    }

    #[test]
    fn the_whole_mac_goes_from_the_list_to_the_password() {
        let mut guide = Guide::new(Kind::AccessibilityByApp, Access::Denied);
        assert_eq!(at(&guide), Line::Add);
        let menu = Sheet {
            layer: 101,
            ..sheet(220.0, 90.0)
        };
        for (sheets, line) in [
            (menu, Line::Pick),
            (REACH, Line::WholeMac),
            (WHOLE_MAC, Line::Confirm),
        ] {
            guide.look(&[sheets], Access::Denied);
            assert_eq!(at(&guide), line);
        }
        guide.look(&[WHOLE_MAC], Access::Full);
        assert!(guide.is_done());
        assert_eq!(guide.page().note, Some((Line::Done, Tone::Done)));
    }

    #[test]
    fn choosing_apps_ends_only_when_the_person_leaves_their_list() {
        let mut guide = Guide::new(Kind::AccessibilityByApp, Access::Denied);
        guide.look(&[APPS], Access::Limited);
        assert_eq!(at(&guide), Line::EachApp);
        assert!(!guide.is_done());
        settle(&mut guide, Access::Limited);
        assert_eq!(guide.page().note, Some((Line::DoneSome, Tone::Done)));
    }

    #[test]
    fn who_already_has_some_apps_opens_audie_in_the_list() {
        let mut guide = Guide::new(Kind::AccessibilityByApp, Access::Limited);
        settle(&mut guide, Access::Limited);
        assert_eq!(at(&guide), Line::OpenApp);
        assert!(!guide.is_done());
        guide.look(&[REACH], Access::Limited);
        assert_eq!(guide.page().note, Some((Line::WrongAdd, Tone::Warning)));
        guide.look(&[APPS], Access::Limited);
        assert_eq!(at(&guide), Line::Widen);
        assert_eq!(guide.page().note, None);
    }

    #[test]
    fn a_switch_is_a_single_place() {
        let mut guide = Guide::new(Kind::Microphone, Access::Denied);
        guide.look(&[REACH], Access::Denied);
        assert_eq!(at(&guide), Line::SwitchOn);
        guide.look(&[], Access::Full);
        assert_eq!(guide.page().note, Some((Line::DoneMicrophone, Tone::Done)));
    }
}
