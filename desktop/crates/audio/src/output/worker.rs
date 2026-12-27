use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use super::feeder::Feeder;
use super::render::{Health, Render};
use super::shared::{Shared, State};
use super::{OpenOutput, OutputStream, Outputs, PlayerEvent};
use crate::{AudioError, DeviceId};

/// While sound comes out: often enough that an event is not late, and far below [`FED_AHEAD`].
const PLAYING: Duration = Duration::from_millis(20);
/// While paused, only to notice a device that went away.
const PAUSED: Duration = Duration::from_millis(250);
/// How early the device is fed. A computer under load may not run the worker for a while.
const FED_AHEAD: Duration = Duration::from_millis(500);
/// A device that asks for nothing for this long is dead, even if it said nothing.
const STALLED: Duration = Duration::from_secs(5);
/// Between two attempts to open a device, which may be on its way: headphones take seconds.
const RETRY: Duration = Duration::from_millis(500);
/// Attempts before the playback pauses and says so.
const ATTEMPTS: u32 = 6;

/// What to do until the next [`Worker::tick`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Next {
    /// Until something changes, or until this long.
    Wait(Option<Duration>),
    Done,
}

/// Runs one playback, one step at a time. It lives on one thread, because a stream does.
pub(super) struct Worker {
    shared: Arc<Shared>,
    outputs: Arc<dyn Outputs>,
    device: Option<DeviceId>,
    /// Sound to have before the first of it plays, in seconds.
    prebuffer: f64,
    events: Box<dyn FnMut(PlayerEvent)>,
    live: Option<Live>,
    started: bool,
    /// A device was open before, so the next one is a change.
    had_device: bool,
    pause_when_gone: bool,
    /// The last device that took sound.
    heard_on: Option<DeviceId>,
    /// It stopped while the playback was not paused, and none has taken sound since: a device on
    /// its way out can still open.
    cut_off: bool,
    failures: u32,
    retry_at: Option<Instant>,
}

struct Live {
    /// Never read: the device plays while it is here.
    _stream: Box<dyn OutputStream>,
    id: Option<DeviceId>,
    feeder: Feeder,
    health: Arc<Health>,
    calls: u64,
    called_at: Instant,
}

impl Live {
    fn is_dead(&mut self, now: Instant) -> bool {
        let calls = self.health.calls.load(Ordering::Relaxed);
        if calls != self.calls {
            self.calls = calls;
            self.called_at = now;
        }
        self.health.failed.load(Ordering::Acquire)
            || now.saturating_duration_since(self.called_at) >= STALLED
    }
}

impl Worker {
    pub(super) fn new(
        shared: Arc<Shared>,
        outputs: Arc<dyn Outputs>,
        device: Option<DeviceId>,
        prebuffer: Duration,
        pause_when_gone: bool,
        events: Box<dyn FnMut(PlayerEvent)>,
    ) -> Self {
        Self {
            shared,
            outputs,
            device,
            prebuffer: prebuffer.as_secs_f64(),
            events,
            live: None,
            started: false,
            had_device: false,
            pause_when_gone,
            heard_on: None,
            cut_off: false,
            failures: 0,
            retry_at: None,
        }
    }

    pub(super) fn tick(&mut self) -> Next {
        let shared = Arc::clone(&self.shared);
        let now = shared.now();
        self.check_device(now);

        let mut state = shared.lock();
        if state.stopped {
            return Next::Done;
        }
        if state.paused {
            // The person paused it, and will be the one to go on.
            self.cut_off = false;
        }
        state.heard.advance(now);
        let at = state.heard.cursor();
        if let Some(at) = at {
            state.queue.release(at);
            shared.notify_room();
        }
        let started = at.is_some() && !self.started;
        let finished = state.queue.is_over(at.unwrap_or_default());
        let open = !finished && self.live.is_none() && self.wants_device(&state, now);
        drop(state);

        if started {
            self.started = true;
            (self.events)(PlayerEvent::Started);
        }
        if finished {
            // The device goes first, so whoever hears of the end finds it closed.
            self.live = None;
            (self.events)(PlayerEvent::Finished);
            return Next::Done;
        }
        // Outside the lock: a device can take seconds to open.
        let ready = if open { self.open() } else { Ok(()) };
        if let Err(error) = ready.and_then(|()| self.feed()) {
            self.fail(error, now);
        }
        self.next(now)
    }

    fn wants_device(&self, state: &State, now: Instant) -> bool {
        let enough = self.had_device
            || state.queue.has_whole_segment()
            || state.queue.waiting_secs() >= self.prebuffer;
        enough && !state.paused && self.retry_at.is_none_or(|at| now >= at)
    }

    fn open(&mut self) -> Result<(), AudioError> {
        let device = self.find_device()?;
        let rate = device.rate();
        let id = device.id();
        let health = Arc::new(Health::default());
        let ahead = f64::from(rate) * FED_AHEAD.as_secs_f64();
        let (render, samples, reports) = Render::new(
            ahead as usize,
            Arc::clone(&self.shared.gate),
            Arc::clone(&health),
        );
        let failed = {
            let health = Arc::clone(&health);
            let shared = Arc::downgrade(&self.shared);
            Box::new(move || {
                health.failed.store(true, Ordering::Release);
                if let Some(shared) = shared.upgrade() {
                    shared.change(|_| ());
                }
            })
        };
        let stream = device.start(render, failed)?;
        let from = {
            let mut state = self.shared.lock();
            state.heard.follow(rate, reports);
            state.heard.cursor().unwrap_or_default()
        };
        self.live = Some(Live {
            _stream: stream,
            id,
            feeder: Feeder::new(from, rate, samples),
            health,
            calls: 0,
            called_at: self.shared.now(),
        });
        self.retry_at = None;
        if std::mem::replace(&mut self.had_device, true) {
            let paused = self.cut_off && self.is_gone();
            // It can have taken seconds, and nothing comes after a stop.
            if self.shared.lock().stopped {
                return Ok(());
            }
            if paused {
                self.cut_off = false;
                self.shared.set_paused(true);
            }
            (self.events)(PlayerEvent::DeviceChanged { paused });
        }
        Ok(())
    }

    /// Whether the last device is no longer there. Another one may only have become the default, or
    /// this one changed its rate. What the system reports is the same for both.
    fn is_gone(&self) -> bool {
        match (&self.heard_on, self.outputs.list()) {
            (Some(id), Ok(devices)) => devices.iter().all(|device| device.id != *id),
            _ => true,
        }
    }

    /// The device that was chosen, or the default one when it is not there.
    fn find_device(&self) -> Result<Box<dyn OpenOutput>, AudioError> {
        match &self.device {
            Some(id) => match self.outputs.open(Some(id)) {
                Err(AudioError::NoDevice) => self.outputs.open(None),
                found => found,
            },
            None => self.outputs.open(None),
        }
    }

    fn feed(&mut self) -> Result<(), AudioError> {
        let Some(live) = &mut self.live else {
            return Ok(());
        };
        let mut state = self.shared.lock();
        let State { queue, heard, .. } = &mut *state;
        live.feeder.fill(queue, heard)
    }

    /// Leaves a device that died. One that never took any sound is a failed attempt: opening it again
    /// at once would only go around in circles.
    fn check_device(&mut self, now: Instant) {
        let Some(live) = &mut self.live else {
            return;
        };
        let dead = live.is_dead(now);
        if live.calls > 0 {
            self.failures = 0;
            self.cut_off = false;
            self.heard_on.clone_from(&live.id);
        }
        if !dead {
            return;
        }
        if live.calls == 0 {
            self.fail(AudioError::failed("the device took no sound"), now);
        } else {
            tracing::info!("the sound output went away");
            self.cut_off = self.pause_when_gone && !self.shared.lock().paused;
            self.leave_device(now);
        }
    }

    fn leave_device(&mut self, now: Instant) {
        self.live = None;
        self.shared.lock().heard.leave(now);
    }

    /// Tries again soon, and gives up after some attempts, keeping the place.
    fn fail(&mut self, error: AudioError, now: Instant) {
        tracing::warn!(%error, "no sound output");
        self.leave_device(now);
        self.failures += 1;
        if self.failures < ATTEMPTS {
            self.retry_at = Some(now + RETRY);
            return;
        }
        self.failures = 0;
        self.retry_at = None;
        self.cut_off = false;
        self.shared.set_paused(true);
        (self.events)(PlayerEvent::Interrupted(error));
    }

    fn next(&self, now: Instant) -> Next {
        let state = self.shared.lock();
        Next::Wait(match (&self.live, state.paused) {
            (Some(_), true) => Some(PAUSED),
            (Some(_), false) => Some(PLAYING),
            (None, true) => None,
            (None, false) => self.retry_at.map(|at| at.saturating_duration_since(now)),
        })
    }
}

impl Drop for Worker {
    /// Nobody plays what comes after this, even if the thread ended by a panic, so a push must not
    /// wait for it.
    fn drop(&mut self) {
        self.shared.stop();
    }
}
