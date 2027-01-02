use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use super::Outputs;
use super::queue::PushError;
use super::shared::{Position, Shared};
use super::worker::{Next, Worker};
use crate::clock::{Clock, system_clock};
use crate::{AudioError, Device, DeviceId};

/// Plays readings.
#[derive(Clone)]
pub struct Player {
    outputs: Arc<dyn Outputs>,
    clock: Clock,
}

/// How to play one reading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayOptions {
    /// None is the default device of the system, also when it becomes another one. A device that is
    /// not there gives way to the default one.
    pub device: Option<DeviceId>,
    /// Unheard sound above which a push waits.
    pub ahead: Duration,
    /// Sound to have before the first of it plays, so that a slow engine does not stutter. A whole
    /// segment is enough, however short.
    pub prebuffer: Duration,
    /// Pause when the device is gone, instead of going on with another one. For whoever takes
    /// [`PlayerEvent::DeviceChanged`] and can resume.
    pub pause_when_gone: bool,
}

impl Default for PlayOptions {
    fn default() -> Self {
        Self {
            device: None,
            ahead: Duration::from_secs(120),
            prebuffer: Duration::from_millis(400),
            pause_when_gone: false,
        }
    }
}

/// What happens to a playback. Nothing comes after `Finished`, or after a stop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayerEvent {
    /// The first sound is being heard.
    Started,
    /// Another device is open, at the same sample. The playback is `paused` when the one before is
    /// gone and [`PlayOptions::pause_when_gone`] asks for it, and [`Playback::resume`] goes on: what
    /// was heard on the headphones is not for the loudspeaker.
    DeviceChanged { paused: bool },
    /// There is no device to go on with. The playback is paused and keeps its place, and
    /// [`Playback::resume`] tries again.
    Interrupted(AudioError),
    /// The last sound was heard, or there was none.
    Finished,
}

impl Player {
    #[must_use]
    pub fn new(outputs: Arc<dyn Outputs>) -> Self {
        Self::with_clock(outputs, system_clock())
    }

    pub(super) fn with_clock(outputs: Arc<dyn Outputs>, clock: Clock) -> Self {
        Self { outputs, clock }
    }

    pub fn devices(&self) -> Result<Vec<Device>, AudioError> {
        self.outputs.list()
    }

    /// Prepares a playback. The device opens with the first sound and closes with the last, or with
    /// the stop.
    ///
    /// `on_event` runs on the thread of the playback, which waits for it. An event on its way when
    /// the playback is stopped may still arrive.
    pub fn play(
        &self,
        options: PlayOptions,
        on_event: impl FnMut(PlayerEvent) + Send + 'static,
    ) -> Result<(Playback, Feed), AudioError> {
        let shared = Arc::new(Shared::new(Arc::clone(&self.clock), options.ahead));
        let outputs = Arc::clone(&self.outputs);
        let for_worker = Arc::clone(&shared);
        std::thread::Builder::new()
            .name("audie-player".into())
            .spawn(move || {
                let mut worker = Worker::new(
                    Arc::clone(&for_worker),
                    outputs,
                    options.device,
                    options.prebuffer,
                    options.pause_when_gone,
                    Box::new(on_event),
                );
                while let Next::Wait(timeout) = worker.tick() {
                    for_worker.wait_for_work(timeout);
                }
            })
            .map_err(AudioError::failed)?;
        Ok(handles(shared))
    }
}

impl fmt::Debug for Player {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Player")
    }
}

/// The two ends of a playback that the app holds.
pub(super) fn handles(shared: Arc<Shared>) -> (Playback, Feed) {
    let playback = Playback(Arc::new(StopOnDrop(Arc::clone(&shared))));
    (playback, Feed(shared))
}

/// Controls a playback, from any thread. No call waits for the device. Dropping the last clone stops
/// it.
#[derive(Clone)]
pub struct Playback(Arc<StopOnDrop>);

struct StopOnDrop(Arc<Shared>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.stop();
    }
}

impl Playback {
    /// Silent from the next buffer of the device on.
    pub fn pause(&self) {
        self.0.0.set_paused(true);
    }

    pub fn resume(&self) {
        self.0.0.set_paused(false);
    }

    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.0.0.lock().paused
    }

    /// Silent from the next buffer of the device on, for good. A push that waits returns.
    pub fn stop(&self) {
        self.0.0.stop();
    }

    /// What is being heard now, None before the first sound.
    #[must_use]
    pub fn position(&self) -> Option<Position> {
        self.0.0.position()
    }
}

impl fmt::Debug for Playback {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Playback").field(&self.position()).finish()
    }
}

/// Takes the sound of a playback, one segment after the other. Dropping it says there is no more.
pub struct Feed(Arc<Shared>);

impl Feed {
    /// Starts the next segment: a stretch made on its own, whose samples are counted from zero.
    pub fn segment(&mut self) -> SegmentFeed<'_> {
        let index = self.0.change(|state| state.queue.begin());
        SegmentFeed {
            shared: &self.0,
            index,
        }
    }

    /// No more sound comes, and the playback ends when the rest was heard.
    pub fn finish(self) {}
}

impl Drop for Feed {
    fn drop(&mut self) {
        self.0.change(|state| state.queue.end());
    }
}

impl fmt::Debug for Feed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Feed")
    }
}

/// Takes the sound of one segment. Dropping it ends the segment.
pub struct SegmentFeed<'a> {
    shared: &'a Shared,
    index: usize,
}

impl SegmentFeed<'_> {
    /// What [`Position::segment`] says while this one is heard.
    #[must_use]
    pub fn index(&self) -> usize {
        self.index
    }

    /// Adds sound to the end of the segment, always at the same `rate`. Waits while there is too
    /// much unheard.
    pub fn push(&mut self, pcm: &[f32], rate: u32) -> Result<(), PushError> {
        // In pieces of a quarter of a second, so that one long call does not go far over the limit.
        let piece = (rate as usize / 4).max(1);
        pcm.chunks(piece)
            .try_for_each(|piece| self.shared.push(piece, rate))
    }
}

impl Drop for SegmentFeed<'_> {
    fn drop(&mut self) {
        self.shared.change(|state| state.queue.close_segment());
    }
}

impl fmt::Debug for SegmentFeed<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SegmentFeed")
            .field("index", &self.index)
            .finish_non_exhaustive()
    }
}
