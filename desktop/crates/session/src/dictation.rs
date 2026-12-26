//! Dictation switched on: a dictation or a reading, never both.

use std::time::Instant;

use crate::effect::Runs;
use crate::keys::{Keys, RELEASE_GRACE};
use crate::reading::Player;
use crate::take::{Flow, Hold, Take};
use crate::{Activation, Effect, Event, Shortcut, Status};

/// What holds the audio session.
#[derive(Debug)]
enum Holder {
    /// Idle or reading.
    Player(Player),
    Take(Take),
}

#[derive(Debug)]
pub(crate) struct Dictation {
    activation: Activation,
    holder: Holder,
}

impl Dictation {
    /// A reading in course goes on.
    pub(crate) fn new(activation: Activation, player: Player) -> Self {
        Self {
            activation,
            holder: Holder::Player(player),
        }
    }

    pub(crate) fn handle(
        &mut self,
        event: Event,
        at: Instant,
        runs: &mut Runs,
        out: &mut Vec<Effect>,
    ) {
        match (&mut self.holder, event) {
            (
                Holder::Player(player),
                Event::Pressed {
                    shortcut: Shortcut::Dictate,
                    source,
                },
            ) => {
                // Silence first, so the reading does not end up in the recording.
                out.extend(player.stop().map(Effect::from));
                let hold = Hold::new(self.activation, source, at);
                self.holder = Holder::Take(Take::start(runs.next(), hold, out));
            }
            (Holder::Player(player), _) => player.handle(event, runs).push_to(out),
            (Holder::Take(take), _) => {
                if let Flow::Over { next } = take.handle(event, self.activation, at, out) {
                    self.holder = match next {
                        Some(hold) => Holder::Take(Take::start(runs.next(), hold, out)),
                        None => Holder::Player(Player::default()),
                    };
                }
            }
        }
    }

    pub(crate) fn set_activation(&mut self, activation: Activation) {
        self.activation = activation;
        // Toggle ignores releases, so a key already down cannot be what ends the recording.
        if activation == Activation::Toggle
            && let Holder::Take(take) = &mut self.holder
        {
            take.lock();
        }
    }

    /// When the release waiting for its grace period will count.
    pub(crate) fn due(&self, keys: &Keys) -> Option<Instant> {
        let Holder::Take(take) = &self.holder else {
            return None;
        };
        take.held_since()?;
        Some(keys.dictate_released_at()? + RELEASE_GRACE)
    }

    /// Counts a release whose grace period is over.
    pub(crate) fn settle_release(&mut self, keys: &Keys, at: Instant, out: &mut Vec<Effect>) {
        if self.due(keys).is_none_or(|due| at < due) {
            return;
        }
        if let Holder::Take(take) = &mut self.holder
            && let Some(pressed_at) = take.held_since()
            && let Some(released_at) = keys.dictate_released_at()
        {
            let held = released_at.saturating_duration_since(pressed_at);
            take.key_released(held, self.activation, out);
        }
    }

    /// Closes whatever dictation has open and gives back the reading half.
    pub(crate) fn switch_off(&mut self, out: &mut Vec<Effect>) -> Player {
        match &mut self.holder {
            Holder::Player(player) => std::mem::take(player),
            Holder::Take(take) => {
                take.abandon(out);
                Player::default()
            }
        }
    }

    pub(crate) fn status(&self) -> Status {
        match &self.holder {
            Holder::Player(player) => player.status(),
            Holder::Take(take) => take.status(),
        }
    }
}
