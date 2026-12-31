//! The machine itself: routes an event to the half that is switched on.

use std::time::Instant;

use crate::dictation::Dictation;
use crate::effect::Runs;
use crate::keys::Keys;
use crate::reading::Player;
use crate::{Activation, Effect, Event, Notice, Permission, RunId, Shortcut, Source};

/// What the session is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Idle,
    Recording {
        run: RunId,
        /// The microphone is capturing, and not still opening.
        open: bool,
        /// The next press ends it, and not the release of the key.
        locked: bool,
    },
    Transcribing {
        run: RunId,
        /// Another recording starts after this one.
        queued: bool,
    },
    Inserting {
        run: RunId,
        /// Another recording starts after this one.
        queued: bool,
    },
    /// The person is choosing the part of the screen to read.
    ChoosingOnScreen(RunId),
    /// Asked for, with no sound yet.
    PreparingReading(RunId),
    Reading(RunId),
    ReadingPaused(RunId),
    /// The app is quitting.
    Closed,
}

#[derive(Debug)]
enum Mode {
    /// Dictation is off. There is no value here that can produce a dictation effect.
    ReadingOnly(Player),
    WithDictation(Dictation),
    Closed,
}

/// The state machine of the shortcuts. See the [crate documentation](crate) for its table.
#[derive(Debug)]
pub struct Session {
    mode: Mode,
    keys: Keys,
    runs: Runs,
}

impl Session {
    /// Starts idle. `None` is dictation switched off.
    #[must_use]
    pub fn new(dictation: Option<Activation>) -> Self {
        let player = Player::default();
        Self {
            mode: match dictation {
                Some(activation) => Mode::WithDictation(Dictation::new(activation, player)),
                None => Mode::ReadingOnly(player),
            },
            keys: Keys::default(),
            runs: Runs::default(),
        }
    }

    /// Takes something that happened at `at` and returns what to do, in order.
    #[must_use = "the machine already counts these effects as done"]
    pub fn handle(&mut self, event: Event, at: Instant) -> Vec<Effect> {
        let mut out = Vec::new();
        // The caller's timer may lose the race with another event.
        if let Mode::WithDictation(dictation) = &mut self.mode {
            dictation.settle_release(&self.keys, at, &mut out);
        }
        match event {
            Event::Tick => {}
            Event::Released(shortcut) => self.keys.release(shortcut, at),
            Event::Pressed {
                shortcut,
                source: Source::Key,
            } if !self.keys.press(shortcut, at) => {}
            Event::DictationOn(activation) => self.dictation_on(activation),
            Event::DictationOff => {
                if let Mode::WithDictation(dictation) = &mut self.mode {
                    self.mode = Mode::ReadingOnly(dictation.switch_off(&mut out));
                }
            }
            Event::Quitting => self.quit(&mut out),
            _ => self.dispatch(event, at, &mut out),
        }
        out
    }

    /// When to call [`handle`](Self::handle) with [`Event::Tick`], if nothing happens before.
    #[must_use]
    pub fn due(&self) -> Option<Instant> {
        match &self.mode {
            Mode::WithDictation(dictation) => dictation.due(&self.keys),
            Mode::ReadingOnly(_) | Mode::Closed => None,
        }
    }

    #[must_use]
    pub fn status(&self) -> Status {
        match &self.mode {
            Mode::ReadingOnly(player) => player.status(),
            Mode::WithDictation(dictation) => dictation.status(),
            Mode::Closed => Status::Closed,
        }
    }

    fn dispatch(&mut self, event: Event, at: Instant, out: &mut Vec<Effect>) {
        if event == Event::PermissionLost(Permission::Shortcuts) {
            self.keys.forget();
        }
        match &mut self.mode {
            Mode::ReadingOnly(player) => {
                player.handle(event, &mut self.runs).push_to(out);
                if let Event::Pressed {
                    shortcut: Shortcut::Dictate,
                    ..
                } = event
                {
                    out.push(Notice::DictationOff.into());
                }
            }
            Mode::WithDictation(dictation) => dictation.handle(event, at, &mut self.runs, out),
            Mode::Closed => {}
        }
    }

    fn dictation_on(&mut self, activation: Activation) {
        match &mut self.mode {
            Mode::ReadingOnly(player) => {
                let player = std::mem::take(player);
                self.mode = Mode::WithDictation(Dictation::new(activation, player));
            }
            Mode::WithDictation(dictation) => dictation.set_activation(activation),
            Mode::Closed => {}
        }
    }

    fn quit(&mut self, out: &mut Vec<Effect>) {
        let mut player = match &mut self.mode {
            Mode::ReadingOnly(player) => std::mem::take(player),
            Mode::WithDictation(dictation) => dictation.switch_off(out),
            Mode::Closed => return,
        };
        out.extend(player.stop().map(Effect::from));
        self.mode = Mode::Closed;
    }
}
