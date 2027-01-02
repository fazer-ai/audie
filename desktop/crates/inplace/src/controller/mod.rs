//! Follows a read and decides, every tick, what the panel draws.
//!
//! The source app's text is a [`TextSurface`] and everything else around the
//! controller is a [`Platform`], so the whole state machine is tested with
//! fakes and a clock moved by hand.
//!
//! [`read`] holds what is known about the read and makes one frame of it,
//! [`segment`] is the text of one segment and where it is, [`word`] the word on
//! screen, and [`clock`] the moment being heard.

mod clock;
mod read;
mod segment;
#[cfg(test)]
mod tests;
mod word;

use std::time::{Duration, Instant};

use audie_timeline::{ChunkTimeline, ReadingEnded, ReadingProgress, ReadingSegment};
use audie_user_text::UserText;

use crate::decide::{Capture, Mode};
use crate::layout::Highlight;
use crate::palette::{Appearance, HighlightColor, HighlightStyle};
use crate::space::{Scale, Space};
use crate::surface::{TextSurface, WindowRef};
use read::{NoFrame, Read};
use segment::Segment;

/// A highlight that cannot be drawn for this long (the text scrolled out of
/// view, the window went to another workspace) gives the text back to the
/// overlay until it can be drawn again.
const HIDDEN_FALLBACK: Duration = Duration::from_millis(1000);

/// How the selection of a segment was read.
pub(crate) enum Source<S: Space> {
    /// None matches the segment.
    Missing,
    /// Through the synthetic copy.
    Copy,
    /// The app gave no way to place it.
    NoPath,
    /// With the text the app holds, and where it is.
    Anchored {
        raw: UserText,
        surface: Box<dyn TextSurface<S>>,
    },
}

impl<S: Space> Source<S> {
    fn capture(&self) -> Capture {
        match self {
            Self::Missing => Capture::Missing,
            Self::Copy => Capture::Copy,
            Self::NoPath => Capture::NoPath,
            Self::Anchored { .. } => Capture::Anchored,
        }
    }
}

/// The look of the highlight, read at each segment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Look {
    pub(crate) enabled: bool,
    pub(crate) style: HighlightStyle,
    pub(crate) color: HighlightColor,
    pub(crate) appearance: Appearance,
}

/// What to draw at a moment of the read.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Drawing<S: Space> {
    pub(crate) highlight: Highlight<S>,
    /// The panel goes right above this window.
    pub(crate) window: WindowRef,
    pub(crate) scale: Scale,
}

/// What is around the controller.
pub(crate) trait Platform {
    type Space: Space;

    /// How the selection of `segment` was read, and the app's text.
    fn open(&mut self, segment: &ReadingSegment) -> Source<Self::Space>;
    fn look(&self) -> Look;
    fn draw(&mut self, drawing: Drawing<Self::Space>);
    fn hide(&mut self);
    /// The overlay shows only its controls (`true`) or the text.
    fn in_place_changed(&mut self, read_id: u64, active: bool);
}

/// Follows one read at a time.
pub(crate) struct Controller<P: Platform> {
    platform: P,
    read: Option<Read<P::Space>>,
}

impl<P: Platform> Controller<P> {
    pub(crate) fn new(platform: P) -> Self {
        Self {
            platform,
            read: None,
        }
    }

    pub(crate) fn platform_mut(&mut self) -> &mut P {
        &mut self.platform
    }

    /// Whether a read is being followed (the caller ticks only then).
    pub(crate) fn following(&self) -> bool {
        self.read.is_some()
    }

    pub(crate) fn on_segment(&mut self, segment: &ReadingSegment) {
        if self.read_with(segment.read_id).is_none() {
            // Before the new text is opened, which may take a while.
            self.platform.hide();
            self.read = None;
        }
        let look = self.platform.look();
        let source = if look.enabled {
            self.platform.open(segment)
        } else {
            Source::Missing
        };
        let state = Segment::open(segment, source);
        let mode = state.mode(look.enabled, state.window_visible(), false);
        tracing::debug!(
            read = segment.read_id,
            segment = segment.segment,
            ?mode,
            "in-place highlight: a segment begins"
        );
        let read = self
            .read
            .get_or_insert_with(|| Read::new(segment.read_id, look));
        read.add_segment(segment.segment, state, look);
        Self::set_active(
            read,
            &mut self.platform,
            matches!(mode, Mode::InPlace { .. }),
        );
    }

    pub(crate) fn on_chunk(&mut self, chunk: ChunkTimeline) {
        if let Some(read) = self.read_with(chunk.read_id) {
            read.add_chunk(chunk);
        }
    }

    pub(crate) fn on_progress(&mut self, progress: &ReadingProgress, now: Instant) {
        if let Some(read) = self.read_with(progress.read_id) {
            read.set_clock(progress, now);
        }
    }

    /// For a reading with no sound yet.
    pub(crate) fn on_pause(&mut self, read_id: u64, is_paused: bool, now: Instant) {
        if let Some(read) = self.read_with(read_id) {
            read.set_paused(is_paused, now);
        }
    }

    pub(crate) fn on_ended(&mut self, ended: &ReadingEnded) {
        if self.read_with(ended.read_id).is_some() {
            self.platform.hide();
            self.read = None;
        }
    }

    /// Lets go of the read being followed, whose text is for the overlay until it ends.
    pub(crate) fn turn_off(&mut self) {
        if let Some(mut read) = self.read.take() {
            self.platform.hide();
            Self::set_active(&mut read, &mut self.platform, false);
        }
    }

    /// The read being followed, when it is `id`.
    fn read_with(&mut self, id: u64) -> Option<&mut Read<P::Space>> {
        self.read.as_mut().filter(|read| read.id() == id)
    }

    /// Draws the moment `now` of the read.
    pub(crate) fn tick(&mut self, now: Instant) {
        let Some(read) = self.read.as_mut() else {
            return;
        };
        let platform = &mut self.platform;
        if read.rests(now) {
            if std::mem::take(&mut read.painted) {
                platform.hide();
            }
            return;
        }
        if read.warm_up(now) {
            Self::set_active(read, platform, true);
        }
        let why = match read.frame(now) {
            // With no word to look for, what was hidden still is.
            Ok(Drawing {
                highlight: Highlight::Gap,
                ..
            }) if read.hidden_since.is_some() => NoFrame::Hidden,
            Ok(drawing) => {
                read.hidden_since = None;
                read.painted = true;
                platform.draw(drawing);
                Self::set_active(read, platform, true);
                return;
            }
            Err(why) => why,
        };
        if read.painted {
            read.painted = false;
            platform.hide();
        }
        match why {
            NoFrame::Idle | NoFrame::Settling => {}
            NoFrame::Fallback => Self::set_active(read, platform, false),
            NoFrame::Hidden => {
                let since = *read.hidden_since.get_or_insert(now);
                if now.saturating_duration_since(since) >= HIDDEN_FALLBACK {
                    Self::set_active(read, platform, false);
                }
            }
        }
    }

    fn set_active(read: &mut Read<P::Space>, platform: &mut P, active: bool) {
        if read.active != Some(active) {
            read.active = Some(active);
            platform.in_place_changed(read.id(), active);
        }
    }
}
