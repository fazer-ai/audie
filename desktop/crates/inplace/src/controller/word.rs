//! The word being read, from one tick to the next.

use std::ops::Range;
use std::time::{Duration, Instant};

use super::read::NoFrame;
use super::segment::Place;
use crate::ink::WordText;
use crate::space::{Rect, Space};
use crate::surface::SurfaceError;

/// While the strong marker redraws a word (paused on it, or a long word), the
/// app's text under it is checked again this often: an edit there would
/// otherwise stay hidden under the redrawn original.
pub(super) const RECHECK: Duration = Duration::from_millis(500);

/// A word: its segment and its range in the display text.
pub(super) type WordKey = (u32, Range<u32>);

/// Why the word cannot be drawn anymore, for the rest of the segment.
pub(super) enum Lost {
    TextChanged,
    Gone,
}

impl From<Lost> for NoFrame {
    fn from(_: Lost) -> Self {
        Self::Fallback
    }
}

/// What a tick found of the word.
pub(super) struct Followed<S: Space> {
    pub(super) rect: Option<Rect<S>>,
    /// The word as the app has it, to be drawn again.
    pub(super) text: Option<WordText>,
    /// It is the same word at another place: the text scrolled.
    pub(super) moved: bool,
}

/// The word on screen.
pub(super) struct Word<S: Space> {
    key: WordKey,
    rect: Option<Rect<S>>,
    /// Its text and font, asked when the word changes and again at each
    /// recheck, so a new font on the same word shows.
    text: Option<WordText>,
    checked_at: Instant,
    /// The last recheck got no answer: the redraw stops until one comes.
    unanswered: bool,
}

/// Follows a word of the display text: checked against the selected text when
/// it changes, and asked where it is at every tick, which is how a scroll shows.
pub(super) fn follow<S: Space>(
    current: &mut Option<Word<S>>,
    key: WordKey,
    place: &Place<S>,
    redraw: bool,
    now: Instant,
) -> Result<Followed<S>, Lost> {
    let same = current.take().filter(|word| word.key == key);
    let changed = same.is_none();
    let word = current.insert(same.unwrap_or(Word {
        key,
        rect: None,
        text: None,
        checked_at: now,
        unanswered: false,
    }));
    let recheck = (word.text.is_some() || word.unanswered)
        && now.saturating_duration_since(word.checked_at) >= RECHECK;
    if changed || recheck {
        word.check(place, redraw, now)?;
    }
    word.locate(place)
}

impl<S: Space> Word<S> {
    fn range(&self) -> Range<u32> {
        self.key.1.clone()
    }

    fn check(&mut self, place: &Place<S>, redraw: bool, now: Instant) -> Result<(), Lost> {
        self.checked_at = now;
        match place.check(self.range()) {
            Ok(Some(app_text)) => {
                self.unanswered = false;
                // The font only serves the strong marker, and the query costs a
                // slow app a few round trips.
                if redraw {
                    self.text = place.word_text(self.range(), &app_text);
                }
                Ok(())
            }
            Ok(None) => Err(Lost::TextChanged),
            Err(SurfaceError::Gone) => Err(Lost::Gone),
            // The text under the word cannot be vouched for, so the word is not
            // redrawn over it until an answer comes.
            Err(SurfaceError::Failed) => {
                self.text = None;
                self.unanswered = true;
                Ok(())
            }
        }
    }

    fn locate(&mut self, place: &Place<S>) -> Result<Followed<S>, Lost> {
        let found = match place.find(self.range()) {
            Ok(found) => found,
            Err(SurfaceError::Gone) => return Err(Lost::Gone),
            Err(SurfaceError::Failed) => {
                return Ok(Followed {
                    rect: None,
                    text: None,
                    moved: false,
                });
            }
        };
        let rect = found.as_ref().map(|f| f.rect);
        let moved = matches!((self.rect, rect), (Some(old), Some(new)) if !old.same_place(&new));
        self.rect = rect;
        Ok(Followed {
            rect,
            // A word cut by the visible area keeps the translucent marker: its
            // text, centered in what is left of it, would sit off the original.
            text: self
                .text
                .clone()
                .filter(|_| found.is_some_and(|f| !f.clipped)),
            moved,
        })
    }
}
