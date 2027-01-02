//! The selection read, with where it is.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use audie_text::markdown::to_display_text;
use audie_user_text::UserText;

use crate::controller::Source;
use crate::space::Space;
use crate::surface::TextSurface;

/// An app that is asked for the first time may only then start to say what it
/// shows, on the Mac a window with a page in it, so a text that is not found is
/// looked for again this often.
const NEXT_LOOK: Duration = Duration::from_millis(250);

/// How long a text is looked for. The reading goes on meanwhile, and its end ends this too. A page
/// that starts to show itself takes two or three seconds, and more on a busy computer.
const LOOK_FOR: Duration = Duration::from_secs(12);

/// Where a selection is, as the lookup answers it.
type Located<S> = Option<Box<dyn TextSurface<S>>>;

enum Origin<S: Space> {
    /// The answers come here: `None` while the text was not found, and at most
    /// one that found it. A lookup that is over closes it.
    Lookup(Receiver<Located<S>>, Wanted),
    Found(Box<dyn TextSurface<S>>),
    Copy,
}

/// Held for as long as someone waits for the lookup, which nothing is sent to.
type Wanted = Sender<()>;

/// How a selection was read, and the selection again when its text may still be
/// found.
pub(super) struct Settled<S: Space> {
    pub(super) source: Source<S>,
    pub(super) later: Option<Selection<S>>,
}

impl<S: Space> Settled<S> {
    const fn last(source: Source<S>) -> Self {
        Self {
            source,
            later: None,
        }
    }
}

/// A selection read aloud. Without it nothing looks for the text, nor at where it was found.
pub(super) struct Selection<S: Space> {
    raw: UserText,
    origin: Origin<S>,
}

/// Waits for the next look, unless it would be too late or for nobody.
fn waits(wanted: &Receiver<()>, until: Instant) -> bool {
    wanted.recv_timeout(NEXT_LOOK) == Err(RecvTimeoutError::Timeout) && Instant::now() < until
}

impl<S: Space> Selection<S> {
    /// Looks for `text` on another thread.
    pub(super) fn look_for(
        text: &str,
        mut locate: impl FnMut(&str) -> Located<S> + Send + 'static,
    ) -> Self {
        let raw = UserText::new(text);
        let (answer, answers) = mpsc::channel();
        let (wanted, still_wanted) = mpsc::channel();
        let selection = Self {
            raw: raw.clone(),
            origin: Origin::Lookup(answers, wanted),
        };
        let spawned = thread::Builder::new()
            .name("in-place-anchor".into())
            .spawn(move || {
                let start = Instant::now();
                let until = start + LOOK_FOR;
                for look in 1_u32.. {
                    let located = locate(raw.expose());
                    let is_found = located.is_some();
                    let took = start.elapsed();
                    if is_found {
                        tracing::info!(look, ?took, "in-place highlight: the text was found");
                    }
                    if answer.send(located).is_err() {
                        tracing::debug!("in-place highlight: a selection was placed too late");
                        return;
                    }
                    if is_found {
                        return;
                    }
                    if !waits(&still_wanted, until) {
                        tracing::info!(look, ?took, "in-place highlight: the text was not found");
                        return;
                    }
                }
            });
        if let Err(error) = spawned {
            tracing::warn!(%error, "in-place highlight: the lookup did not start");
        }
        selection
    }

    pub(super) fn copied(text: &str) -> Self {
        Self {
            raw: UserText::new(text),
            origin: Origin::Copy,
        }
    }

    /// Whether a segment that displays `text` is of this selection.
    pub(super) fn displays(&self, text: &str) -> bool {
        to_display_text(self.raw.expose()) == text
    }

    /// How the selection was read, waiting up to `limit` for the first answer of
    /// a lookup. Until it finds the text, the text counts as not placed.
    pub(super) fn settle(self, limit: Duration) -> Settled<S> {
        let Self { raw, origin } = self;
        match origin {
            Origin::Copy => Settled::last(Source::Copy),
            Origin::Found(surface) => Settled::last(Source::Anchored { raw, surface }),
            Origin::Lookup(answers, wanted) => match answers.recv_timeout(limit) {
                Ok(Some(surface)) => Settled::last(Source::Anchored { raw, surface }),
                Ok(None) | Err(RecvTimeoutError::Timeout) => Settled {
                    source: Source::NoPath,
                    later: Some(Self {
                        raw,
                        origin: Origin::Lookup(answers, wanted),
                    }),
                },
                Err(RecvTimeoutError::Disconnected) => Settled::last(Source::NoPath),
            },
        }
    }

    /// Whether the lookup found the text by now. `None` when it is over without it.
    pub(super) fn look(&mut self) -> Option<bool> {
        let Origin::Lookup(answers, _) = &self.origin else {
            return Some(true);
        };
        loop {
            match answers.try_recv() {
                Ok(Some(surface)) => {
                    self.origin = Origin::Found(surface);
                    return Some(true);
                }
                Ok(None) => {}
                Err(TryRecvError::Empty) => return Some(false),
                Err(TryRecvError::Disconnected) => return None,
            }
        }
    }
}
