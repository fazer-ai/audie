//! A device that only plays when the test says so, and a playback over it.

use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use super::MS;
use crate::output::player::handles;
use crate::output::shared::Shared;
use crate::output::worker::{Next, Worker};
use crate::{
    AudioError, Connection, Device, DeviceId, Feed, OpenOutput, OutputStream, Outputs, PlayOptions,
    PlayState, Playback, PlayerEvent, Position, Render,
};

/// A desk with devices that can be plugged in and out.
#[derive(Default)]
struct Desk {
    /// Name and rate. The first is the default one.
    devices: Vec<(&'static str, u32)>,
    /// Times one was opened, by name.
    opened: Vec<&'static str>,
    running: Option<Running>,
}

struct Running {
    render: Render,
    failed: Box<dyn Fn() + Send>,
}

#[derive(Clone, Default)]
pub(super) struct FakeOutputs(Arc<Mutex<Desk>>);

impl FakeOutputs {
    pub(super) fn with(devices: &[(&'static str, u32)]) -> Self {
        let outputs = Self::default();
        outputs.plug(devices);
        outputs
    }

    pub(super) fn plug(&self, devices: &[(&'static str, u32)]) {
        self.0.lock().unwrap().devices = devices.to_vec();
    }

    pub(super) fn opened(&self) -> Vec<&'static str> {
        self.0.lock().unwrap().opened.clone()
    }

    pub(super) fn is_running(&self) -> bool {
        self.0.lock().unwrap().running.is_some()
    }

    pub(super) fn fail(&self) {
        (self.0.lock().unwrap().running.as_ref().unwrap().failed)();
    }

    /// One call of the device, for sound that leaves the speaker at `heard_at`.
    pub(super) fn call(&self, frames: usize, heard_at: Instant) -> Vec<f32> {
        let mut out = Vec::new();
        if let Some(running) = &mut self.0.lock().unwrap().running {
            running
                .render
                .render(frames, heard_at, |sample| out.push(sample));
            assert_eq!(out.len(), frames, "every frame is written");
        }
        out
    }
}

impl Outputs for FakeOutputs {
    fn list(&self) -> Result<Vec<Device>, AudioError> {
        let desk = self.0.lock().unwrap();
        let device = |(i, (name, _)): (usize, &(&str, u32))| Device {
            id: DeviceId::new(*name),
            name: (*name).to_owned(),
            connection: Connection::Other,
            is_default: i == 0,
            id_is_stable: true,
        };
        Ok(desk.devices.iter().enumerate().map(device).collect())
    }

    fn open(&self, id: Option<&DeviceId>) -> Result<Box<dyn OpenOutput>, AudioError> {
        let desk = self.0.lock().unwrap();
        let (name, rate) = *match id {
            Some(id) => desk.devices.iter().find(|(name, _)| *name == id.as_str()),
            None => desk.devices.first(),
        }
        .ok_or(AudioError::NoDevice)?;
        Ok(Box::new(FakeDevice {
            desk: Arc::clone(&self.0),
            name,
            rate,
        }))
    }
}

struct FakeDevice {
    desk: Arc<Mutex<Desk>>,
    name: &'static str,
    rate: u32,
}

impl OpenOutput for FakeDevice {
    fn id(&self) -> Option<DeviceId> {
        Some(DeviceId::new(self.name))
    }

    fn rate(&self) -> u32 {
        self.rate
    }

    fn start(
        self: Box<Self>,
        render: Render,
        failed: Box<dyn Fn() + Send>,
    ) -> Result<Box<dyn OutputStream>, AudioError> {
        let mut desk = self.desk.lock().unwrap();
        assert!(desk.running.is_none(), "one device at a time");
        desk.running = Some(Running { render, failed });
        desk.opened.push(self.name);
        Ok(Box::new(FakeStream(Arc::clone(&self.desk))))
    }
}

struct FakeStream(Arc<Mutex<Desk>>);

impl OutputStream for FakeStream {}

impl Drop for FakeStream {
    fn drop(&mut self) {
        self.0.lock().unwrap().running = None;
    }
}

/// A playback whose worker and clock only move by hand.
pub(super) struct Stage {
    outputs: FakeOutputs,
    pub(super) now: Arc<Mutex<Instant>>,
    pub(super) worker: Worker,
    pub(super) playback: Playback,
    pub(super) feed: Option<Feed>,
    pub(super) events: mpsc::Receiver<PlayerEvent>,
    /// Between a call of the device and the speaker.
    pub(super) delay: Duration,
}

impl Stage {
    pub(super) fn new(outputs: &FakeOutputs) -> Self {
        Self::with_device(outputs, None)
    }

    pub(super) fn with_device(outputs: &FakeOutputs, device: Option<DeviceId>) -> Self {
        Self::with(outputs, device, true)
    }

    /// One that nobody resumes, like a short sound.
    pub(super) fn unattended(outputs: &FakeOutputs) -> Self {
        Self::with(outputs, None, false)
    }

    fn with(outputs: &FakeOutputs, device: Option<DeviceId>, pause_when_gone: bool) -> Self {
        let now = Arc::new(Mutex::new(Instant::now()));
        let clock = Arc::clone(&now);
        let options = PlayOptions::default();
        let shared = Arc::new(Shared::new(
            Arc::new(move || *clock.lock().unwrap()),
            options.ahead,
        ));
        let (send, events) = mpsc::channel();
        let worker = Worker::new(
            Arc::clone(&shared),
            Arc::new(outputs.clone()),
            device,
            options.prebuffer,
            pause_when_gone,
            Box::new(move |event| send.send(event).unwrap()),
        );
        let (playback, feed) = handles(shared);
        Self {
            outputs: outputs.clone(),
            now,
            worker,
            playback,
            feed: Some(feed),
            events,
            delay: Duration::ZERO,
        }
    }

    pub(super) fn segment(&mut self, pcm: &[f32], rate: u32) {
        let mut segment = self.feed.as_mut().unwrap().segment();
        segment.push(pcm, rate).unwrap();
    }

    pub(super) fn end(&mut self) {
        self.feed = None;
    }

    pub(super) fn pass(&self, time: Duration) {
        *self.now.lock().unwrap() += time;
    }

    /// Lets the device play for `time` or to the end, in calls of 10 ms, and gives what came out.
    pub(super) fn play(&mut self, rate: u32, time: Duration) -> Vec<f32> {
        let mut out = Vec::new();
        for _ in 0..time.as_millis() / 10 {
            if self.worker.tick() == Next::Done {
                return out;
            }
            let now = *self.now.lock().unwrap();
            out.extend(self.outputs.call(rate as usize / 100, now + self.delay));
            self.pass(10 * MS);
        }
        self.worker.tick();
        out
    }

    pub(super) fn at(&self) -> Option<(usize, u64)> {
        self.playback.position().map(
            |Position {
                 segment, sample, ..
             }| (segment, sample),
        )
    }

    pub(super) fn state(&self) -> PlayState {
        self.playback.position().unwrap().state
    }

    pub(super) fn events(&self) -> Vec<PlayerEvent> {
        self.events.try_iter().collect()
    }
}
