//! What runs the highlight: the selection remembered until its reading starts,
//! and the thread that follows it.
//!
//! A system backend gives a [`Panel`] to draw on, an [`Upkeep`] when it changes
//! something in other apps, and, at each selection, a way to find where it is.
//! The app hands over the reading's events and is told when the text is
//! highlighted in place and when it has to be shown elsewhere.

mod captures;
#[cfg(test)]
mod tests;
mod worker;

use std::io;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use audie_timeline::{ChunkTimeline, ReadingEnded, ReadingProgress, ReadingSegment};

use crate::palette::{HighlightColor, HighlightStyle};
use crate::panel::Panel;
use crate::space::Space;
use crate::surface::TextSurface;
use captures::Selection;
use worker::{Message, Worker};

/// How long dropping the highlighter waits for the panel to be hidden and the
/// other apps left as they were.
const STOP_LIMIT: Duration = Duration::from_millis(500);

/// What the user chose for the highlight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HighlightOptions {
    pub enabled: bool,
    pub style: HighlightStyle,
    pub color: HighlightColor,
}

impl Default for HighlightOptions {
    fn default() -> Self {
        Self {
            enabled: true,
            style: HighlightStyle::default(),
            color: HighlightColor::default(),
        }
    }
}

/// What happened to a reading.
#[derive(Debug, Clone, PartialEq)]
pub enum ReadingEvent {
    Segment(ReadingSegment),
    Chunk(ChunkTimeline),
    Progress(ReadingProgress),
    /// The person has it paused, or not anymore, before its first sound: there is no progress to say
    /// so.
    PausedBefore {
        read_id: u64,
        is_paused: bool,
    },
    Ended(ReadingEnded),
}

/// Whether a read is highlighted over the source app. While it is not, the text
/// has to be shown elsewhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InPlaceHighlight {
    pub read_id: u64,
    pub active: bool,
}

/// What a backend changed in other apps to read them, and has to undo (see
/// [`chromium`](crate::chromium)). Called on the highlight's worker thread. `()`
/// is a backend that changes nothing.
pub trait Upkeep: Send {
    fn reading_ended(&mut self) {}

    /// No reading is being followed: undoes what is due, and tells when to be
    /// asked again. Also asked after each [`Highlighter::wake`].
    fn idle(&mut self, _now: Instant) -> Option<Instant> {
        None
    }

    /// The highlight stops for good: undoes everything.
    fn stop(&mut self) {}
}

impl Upkeep for () {}

/// Nothing here is left half written by a panic.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The highlight, running. Dropping it hides the panel and undoes what the
/// backend changed in other apps.
pub struct Highlighter<S: Space> {
    options: Arc<Mutex<HighlightOptions>>,
    messages: Sender<Message<S>>,
    /// Closes when the worker is done.
    done: Mutex<Receiver<()>>,
}

impl<S: Space> Highlighter<S> {
    /// Starts the worker. `on_change` is called on its thread.
    pub fn start(
        panel: impl Panel<S> + 'static,
        upkeep: impl Upkeep + 'static,
        options: HighlightOptions,
        on_change: impl FnMut(InPlaceHighlight) + Send + 'static,
    ) -> io::Result<Self> {
        let options = Arc::new(Mutex::new(options));
        let worker = Worker::new(
            Arc::clone(&options),
            panel,
            upkeep,
            on_change,
            Instant::now(),
        );
        let (messages, inbox) = mpsc::channel();
        let (alive, done) = mpsc::channel();
        thread::Builder::new()
            .name("in-place-highlight".into())
            .spawn(move || {
                worker.run(&inbox);
                drop(alive);
            })?;
        Ok(Self {
            options,
            messages,
            done: Mutex::new(done),
        })
    }

    pub fn options(&self) -> HighlightOptions {
        *lock(&self.options)
    }

    /// Takes effect at the next segment. Turning the highlight off does at once.
    pub fn set_options(&self, options: HighlightOptions) {
        *lock(&self.options) = options;
        if !options.enabled {
            self.send(Message::TurnOff);
        }
    }

    /// Remembers a selection that is about to be read aloud, and looks for where
    /// it is on a thread of its own: reading the selection never waits for it. It
    /// is forgotten at the next selection, or when its reading ends.
    ///
    /// `text` is the text that is read, wherever it came from. `locate` gets it
    /// and finds it in the source app, or answers `None` when that app has no
    /// way to place it. It is asked again for a few seconds when it does not find it.
    pub fn capture(
        &self,
        text: &str,
        locate: impl FnMut(&str) -> Option<Box<dyn TextSurface<S>>> + Send + 'static,
    ) {
        self.send(Message::Selected(Selection::look_for(text, locate)));
    }

    /// Remembers a selection that nothing can place.
    pub fn capture_copy(&self, text: &str) {
        self.send(Message::Selected(Selection::copied(text)));
    }

    pub fn reading(&self, event: ReadingEvent) {
        self.send(Message::Reading(event));
    }

    /// Has [`Upkeep::idle`] asked again: the backend just changed something in
    /// another app, for a reading that may never start.
    pub fn wake(&self) {
        self.send(Message::Wake);
    }

    fn send(&self, message: Message<S>) {
        if self.messages.send(message).is_err() {
            tracing::debug!("in-place highlight: the worker is gone");
        }
    }
}

impl<S: Space> Drop for Highlighter<S> {
    fn drop(&mut self) {
        self.send(Message::Stop);
        if lock(&self.done).recv_timeout(STOP_LIMIT) == Err(RecvTimeoutError::Timeout) {
            tracing::warn!("in-place highlight: the worker did not stop in time");
        }
    }
}
