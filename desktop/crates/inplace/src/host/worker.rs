//! The thread that follows a reading.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use audie_timeline::ReadingSegment;

use super::captures::Selection;
use super::{HighlightOptions, InPlaceHighlight, ReadingEvent, Upkeep, lock};
use crate::controller::{Controller, Drawing, Look, Platform, Source};
use crate::layout::layout;
use crate::panel::{Panel, PanelFrame, Shown};
use crate::space::Space;

/// How often the highlight is redrawn: asking for a rectangle costs well under a
/// millisecond, so the word and a scroll are followed at about 30 Hz.
pub(super) const TICK: Duration = Duration::from_millis(30);

/// How long a segment waits for a lookup that is not done. It takes a few
/// milliseconds, and the segment arrives with the first audio, well after it.
const ANCHOR_WAIT: Duration = Duration::from_millis(500);

pub(super) enum Message<S: Space> {
    /// It comes before its segment, in the same queue, so what is kept is never of a reading that is
    /// over.
    Selected(Selection<S>),
    Reading(ReadingEvent),
    TurnOff,
    Wake,
    Stop,
}

/// The controller's platform: the selection, the panel and the app.
struct Stage<S: Space, P, F> {
    options: Arc<Mutex<HighlightOptions>>,
    /// The one whose segment did not begin yet.
    selection: Option<Selection<S>>,
    panel: Shown<S, P>,
    on_change: F,
    /// The read the app was last told is highlighted in place.
    in_place: Option<u64>,
    /// The segment being read with its text not found yet.
    late: Option<(ReadingSegment, Selection<S>)>,
}

impl<S: Space, P, F> Stage<S, P, F> {
    /// The segment whose text was found by now, which opens again with it.
    fn found_late(&mut self) -> Option<ReadingSegment> {
        let (segment, mut selection) = self.late.take()?;
        match selection.look() {
            Some(true) => {
                tracing::debug!("in-place highlight: the text was found late");
                self.selection = Some(selection);
                Some(segment)
            }
            Some(false) => {
                self.late = Some((segment, selection));
                None
            }
            None => None,
        }
    }

    /// Nothing looks for a text anymore, nor at where one was found.
    fn forget(&mut self) {
        self.selection = None;
        self.late = None;
    }
}

impl<S, P, F> Platform for Stage<S, P, F>
where
    S: Space,
    P: Panel<S>,
    F: FnMut(InPlaceHighlight),
{
    type Space = S;

    fn open(&mut self, segment: &ReadingSegment) -> Source<S> {
        let selection = self.selection.take();
        let Some(selection) = selection.filter(|it| it.displays(&segment.display_text)) else {
            return Source::Missing;
        };
        let settled = selection.settle(ANCHOR_WAIT);
        self.late = settled.later.map(|selection| (segment.clone(), selection));
        settled.source
    }

    fn look(&self) -> Look {
        let options = *lock(&self.options);
        Look {
            enabled: options.enabled,
            style: options.style,
            color: options.color,
            appearance: self.panel.appearance(),
        }
    }

    fn draw(&mut self, drawing: Drawing<S>) {
        match layout(&drawing.highlight, drawing.scale) {
            Some(layout) => self.panel.show(PanelFrame {
                layout,
                window: drawing.window,
                scale: drawing.scale,
            }),
            None => self.panel.hide(),
        }
    }

    fn hide(&mut self) {
        self.panel.hide();
    }

    fn in_place_changed(&mut self, read_id: u64, active: bool) {
        tracing::debug!(read = read_id, active, "in-place highlight");
        self.in_place = active.then_some(read_id);
        (self.on_change)(InPlaceHighlight { read_id, active });
    }
}

pub(super) struct Worker<S: Space, P: Panel<S>, U, F: FnMut(InPlaceHighlight)> {
    controller: Controller<Stage<S, P, F>>,
    upkeep: U,
    next_tick: Instant,
    /// When the upkeep asked to be called, with no reading being followed.
    idle_until: Option<Instant>,
}

impl<S, P, U, F> Worker<S, P, U, F>
where
    S: Space,
    P: Panel<S>,
    U: Upkeep,
    F: FnMut(InPlaceHighlight),
{
    pub(super) fn new(
        options: Arc<Mutex<HighlightOptions>>,
        panel: P,
        upkeep: U,
        on_change: F,
        now: Instant,
    ) -> Self {
        Self {
            controller: Controller::new(Stage {
                options,
                selection: None,
                panel: Shown::new(panel),
                on_change,
                in_place: None,
                late: None,
            }),
            upkeep,
            next_tick: now,
            idle_until: None,
        }
    }

    /// Follows readings until told to stop. A panic in the backend ends the
    /// highlight, never the app, and never leaves the panel on screen.
    pub(super) fn run(mut self, messages: &Receiver<Message<S>>) {
        if catch_unwind(AssertUnwindSafe(|| self.follow(messages))).is_err() {
            tracing::error!("in-place highlight: the worker panicked, no highlight until restart");
        }
        self.finish();
    }

    fn follow(&mut self, messages: &Receiver<Message<S>>) {
        loop {
            let message = match self.wait(Instant::now()) {
                Some(wait) => messages.recv_timeout(wait),
                None => messages.recv().map_err(RecvTimeoutError::from),
            };
            match message {
                Ok(Message::Selected(selection)) => {
                    self.selected(selection);
                    continue;
                }
                Ok(Message::Reading(event)) => self.reading(event, Instant::now()),
                Ok(Message::TurnOff) => self.turn_off(),
                Ok(Message::Wake) | Err(RecvTimeoutError::Timeout) => {}
                Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => return,
            }
            self.turn(Instant::now());
        }
    }

    /// How long there is nothing to do, unless a message comes. `None`: until
    /// one does.
    pub(super) fn wait(&self, now: Instant) -> Option<Duration> {
        let until = if self.controller.following() {
            Some(self.next_tick)
        } else {
            self.idle_until
        };
        until.map(|until| until.saturating_duration_since(now))
    }

    pub(super) fn selected(&mut self, selection: Selection<S>) {
        self.controller.platform_mut().selection = Some(selection);
    }

    pub(super) fn turn_off(&mut self) {
        self.controller.platform_mut().forget();
        self.controller.turn_off();
    }

    fn segment(&mut self, segment: &ReadingSegment) {
        self.controller.platform_mut().late = None;
        self.controller.on_segment(segment);
        // With the highlight off it was not even asked for.
        self.controller.platform_mut().selection = None;
    }

    pub(super) fn reading(&mut self, event: ReadingEvent, now: Instant) {
        match event {
            ReadingEvent::Segment(segment) => self.segment(&segment),
            ReadingEvent::Chunk(chunk) => self.controller.on_chunk(chunk),
            ReadingEvent::Progress(progress) => self.controller.on_progress(&progress, now),
            ReadingEvent::PausedBefore { read_id, is_paused } => {
                self.controller.on_pause(read_id, is_paused, now);
            }
            ReadingEvent::Ended(ended) => {
                self.controller.platform_mut().forget();
                self.controller.on_ended(&ended);
                self.upkeep.reading_ended();
            }
        }
    }

    /// Does what is due. A frame that is late is dropped, not made up for.
    pub(super) fn turn(&mut self, now: Instant) {
        if !self.controller.following() {
            self.idle_until = self.upkeep.idle(now);
        } else if now >= self.next_tick {
            if let Some(segment) = self.controller.platform_mut().found_late() {
                self.segment(&segment);
            }
            self.controller.tick(now);
            self.next_tick = now + TICK;
        }
    }

    /// Leaves nothing behind: the panel, what changed in other apps, and an app
    /// that thinks the text is highlighted in place.
    fn finish(mut self) {
        let around = self.controller.platform_mut();
        around.panel.close();
        if let Some(read_id) = around.in_place {
            around.in_place_changed(read_id, false);
        }
        self.upkeep.stop();
    }
}
