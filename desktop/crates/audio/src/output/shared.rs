use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use super::heard::Heard;
use super::queue::{PushError, Queue};
use super::render::Gate;
use crate::clock::Clock;

/// What is being heard now, with the delay of the device already taken out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    /// Which segment, counted from zero in the order they were started.
    pub segment: usize,
    /// Samples of the segment heard, at the rate it was given in.
    pub sample: u64,
    pub state: PlayState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayState {
    Playing,
    Paused,
    /// Nothing sounds because there is nothing to play yet, or no device to play it on.
    Waiting,
}

/// What the handles and the worker of one playback have in common.
pub(super) struct Shared {
    state: Mutex<State>,
    pub gate: Arc<Gate>,
    clock: Clock,
    /// Seconds of unheard sound above which a push waits.
    ahead: f64,
    /// Wakes the worker.
    work: Condvar,
    /// Wakes a push that waits.
    room: Condvar,
}

#[derive(Default)]
pub(super) struct State {
    pub queue: Queue,
    pub heard: Heard,
    pub paused: bool,
    pub stopped: bool,
    /// Something changed since the worker last looked.
    changed: bool,
}

impl Shared {
    pub(super) fn new(clock: Clock, ahead: Duration) -> Self {
        let gate = Arc::new(Gate::default());
        gate.set_open(true);
        Self {
            state: Mutex::default(),
            gate,
            clock,
            ahead: ahead.as_secs_f64(),
            work: Condvar::new(),
            room: Condvar::new(),
        }
    }

    pub(super) fn now(&self) -> std::time::Instant {
        (self.clock)()
    }

    pub(super) fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes something the worker has to act on.
    pub(super) fn change<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        let mut state = self.lock();
        let result = change(&mut state);
        state.changed = true;
        self.work.notify_one();
        result
    }

    pub(super) fn set_paused(&self, paused: bool) {
        if paused {
            self.gate.set_open(false);
        }
        self.change(|state| {
            state.paused = paused;
            self.gate.set_open(!paused && !state.stopped);
        });
    }

    pub(super) fn stop(&self) {
        // Before the lock, so nothing the worker is doing delays the silence.
        self.gate.set_open(false);
        self.change(|state| {
            state.stopped = true;
            state.queue = Queue::default();
        });
        self.room.notify_all();
    }

    /// Queues `pcm` in the last segment, waiting while there is too much ahead.
    pub(super) fn push(&self, pcm: &[f32], rate: u32) -> Result<(), PushError> {
        let mut state = self.lock();
        while !state.stopped && state.queue.waiting_secs() >= self.ahead {
            state = self
                .room
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
        if state.stopped {
            return Err(PushError::Stopped);
        }
        state.queue.push(pcm, rate)?;
        state.changed = true;
        self.work.notify_one();
        Ok(())
    }

    pub(super) fn notify_room(&self) {
        self.room.notify_all();
    }

    /// Waits for a change, or for `timeout`.
    pub(super) fn wait_for_work(&self, timeout: Option<Duration>) {
        let mut state = self.lock();
        if !state.changed {
            state = match timeout {
                Some(timeout) => {
                    self.work
                        .wait_timeout(state, timeout)
                        .unwrap_or_else(PoisonError::into_inner)
                        .0
                }
                None => self
                    .work
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner),
            };
        }
        state.changed = false;
    }

    pub(super) fn position(&self) -> Option<Position> {
        let mut state = self.lock();
        state.heard.advance(self.now());
        let at = state.heard.cursor()?;
        Some(Position {
            segment: at.segment,
            sample: at.sample,
            state: if state.paused {
                PlayState::Paused
            } else if state.heard.is_sounding() {
                PlayState::Playing
            } else {
                PlayState::Waiting
            },
        })
    }
}
