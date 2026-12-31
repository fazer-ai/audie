//! The complete accessibility mode of Chromium apps, turned on to read from them and off after.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use audie_inplace::Upkeep;
use audie_inplace::chromium::{Family, Lease, Requested};

use crate::host::Host;

/// The modes this app turned on. The lookup of a selection turns them on, the surface that reads
/// from the page notices when someone else turned one off, and [`ModeUpkeep`] turns them off.
pub(crate) struct Modes<H> {
    host: H,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    lease: Lease,
    /// Nobody is left to turn a mode off again.
    stopped: bool,
}

impl<H: Host> Modes<H> {
    pub(crate) fn new(host: H) -> Self {
        Self {
            host,
            state: Mutex::default(),
        }
    }

    /// Held while an app is asked. A mode turned off for the last reading while the next one takes
    /// it for granted would leave that one with no rectangles.
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Turns the mode of an app on, unless it is on already. Only a mode turned on here is turned
    /// off later.
    pub(crate) fn request(&self, process: i32, family: Family) {
        let mut state = self.state();
        if state.stopped {
            return;
        }
        let requested = state
            .lease
            .request(process, family, self.host.now(), &self.host);
        if requested == Requested::TurnedOn {
            tracing::info!(
                ?family,
                "in-place highlight: the app was asked for its pages"
            );
        } else {
            tracing::debug!(process, ?family, ?requested, "in-place highlight: the mode");
        }
    }

    /// The page stopped giving rectangles. Whether that is because someone else turned off the mode
    /// that was turned on here.
    pub(crate) fn rectangles_lost(&self, process: i32, family: Family) -> bool {
        self.state()
            .lease
            .rectangles_lost(process, family, &self.host)
    }
}

pub(crate) struct ModeUpkeep<H>(pub Arc<Modes<H>>);

impl<H: Host> Upkeep for ModeUpkeep<H> {
    fn reading_ended(&mut self) {
        let now = self.0.host.now();
        self.0.state().lease.reading_ended(now);
    }

    fn idle(&mut self, now: Instant) -> Option<Instant> {
        let mut state = self.0.state();
        for (process, family) in state.lease.take_due(now) {
            if self.0.host.turn_off(process, family) {
                state.lease.released(process);
            } else if !state.lease.release_failed(process, family, now) {
                tracing::warn!(process, ?family, "in-place highlight: the mode stays on");
            }
        }
        state.lease.due()
    }

    fn stop(&mut self) {
        let mut state = self.0.state();
        state.stopped = true;
        for (process, family) in state.lease.take_all() {
            if !self.0.host.turn_off(process, family) {
                tracing::warn!(process, ?family, "in-place highlight: the mode stays on");
            }
        }
    }
}
