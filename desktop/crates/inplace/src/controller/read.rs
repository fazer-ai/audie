//! What is known about the read being followed, and one frame of it.

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::time::{Duration, Instant};

use audie_timeline::{ChunkTimeline, FallbackReason, PlaybackState, ReadingProgress, TimedSpan};

use super::clock::{Clock, sentence_at, word_at};
use super::segment::Segment;
use super::word::{Lost, Word, follow};
use super::{Drawing, Look};
use crate::decide::{Fallback, Mode};
use crate::layout::Highlight;
use crate::palette::{HighlightStyle, colors};
use crate::space::{Rect, Space};
use crate::surface::TextSurface;

/// After the source window or the text moves, the highlight stays hidden until
/// nothing moved for this long.
pub(super) const SETTLE: Duration = Duration::from_millis(150);

/// A reading paused for this long may have been forgotten, and nothing looks at
/// the screen for it until it goes on.
pub(super) const LONG_PAUSE: Duration = Duration::from_secs(30);

/// Why nothing is drawn at a moment of the read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NoFrame {
    /// Nothing is being read now (before the first audio, between texts).
    Idle,
    /// The overlay shows the text.
    Fallback,
    /// Something moved, wait for it to stop.
    Settling,
    /// Cannot be drawn now (scrolled out of view, window hidden or covered).
    Hidden,
}

/// A sentence: its segment and its range in the display text.
type SentenceKey = (u32, Range<u32>);

pub(super) struct Read<S: Space> {
    id: u64,
    segments: HashMap<u32, Segment<S>>,
    chunks: BTreeMap<u32, ChunkTimeline>,
    clock: Option<Clock>,
    /// Since when the person has it paused. Waiting for the voice is not it.
    paused_since: Option<Instant>,
    resting: bool,
    look: Look,
    word: Option<Word<S>>,
    /// The sentence on screen, until something moves, and its lines when it is
    /// the sentence that is drawn.
    sentence: Option<(SentenceKey, Vec<Rect<S>>)>,
    last_window: Option<Rect<S>>,
    settle_until: Option<Instant>,
    /// What the overlay was last told.
    pub(super) active: Option<bool>,
    pub(super) hidden_since: Option<Instant>,
    pub(super) painted: bool,
}

fn text_range(span: &TimedSpan) -> Range<u32> {
    span.text_start..span.text_end
}

impl<S: Space> Read<S> {
    pub(super) fn new(id: u64, look: Look) -> Self {
        Self {
            id,
            segments: HashMap::new(),
            chunks: BTreeMap::new(),
            clock: None,
            paused_since: None,
            resting: false,
            look,
            word: None,
            sentence: None,
            last_window: None,
            settle_until: None,
            active: None,
            hidden_since: None,
            painted: false,
        }
    }

    pub(super) fn id(&self) -> u64 {
        self.id
    }

    pub(super) fn add_segment(&mut self, index: u32, segment: Segment<S>, look: Look) {
        self.look = look;
        if self.resting
            && let Some(place) = &segment.place
        {
            place.surface.rest();
        }
        self.segments.insert(index, segment);
    }

    /// Keeps the chunk, unless a newer revision of it is already here.
    pub(super) fn add_chunk(&mut self, chunk: ChunkTimeline) {
        let newer = self
            .chunks
            .get(&chunk.chunk)
            .is_none_or(|old| old.revision <= chunk.revision);
        if newer {
            self.chunks.insert(chunk.chunk, chunk);
        }
    }

    pub(super) fn set_clock(&mut self, progress: &ReadingProgress, now: Instant) {
        self.clock = Some(Clock::new(progress, now));
        self.set_paused(progress.state == PlaybackState::Paused, now);
    }

    pub(super) fn set_paused(&mut self, is_paused: bool, now: Instant) {
        if is_paused {
            self.paused_since.get_or_insert(now);
            return;
        }
        self.paused_since = None;
        if std::mem::take(&mut self.resting) {
            self.sentence = None;
            self.surfaces().for_each(TextSurface::wake);
        }
    }

    /// Whether the pause is so long that the mark goes, with what looks for it.
    pub(super) fn rests(&mut self, now: Instant) -> bool {
        let is_long = self
            .paused_since
            .is_some_and(|since| now.saturating_duration_since(since) >= LONG_PAUSE);
        if is_long && !self.resting {
            // All of them, and not only until the first that does.
            self.resting = self.surfaces().filter(|it| it.rest()).count() > 0;
        }
        self.resting
    }

    fn surfaces(&self) -> impl Iterator<Item = &dyn TextSurface<S>> {
        let places = self.segments.values().filter_map(|it| it.place.as_ref());
        places.map(|place| &*place.surface)
    }

    /// Asks again for the first word while the voice is loaded, which can take
    /// longer than a surface warms up. Whether a segment is placed by it.
    pub(super) fn warm_up(&mut self, now: Instant) -> bool {
        if self.clock.is_some() {
            return false;
        }
        let enabled = self.look.enabled;
        self.segments.values_mut().any(|segment| {
            segment.retry_first_word(None, now)
                && matches!(
                    segment.mode(enabled, segment.window_visible(), false),
                    Mode::InPlace { .. }
                )
        })
    }

    /// What to draw at `now`, or why nothing is.
    pub(super) fn frame(&mut self, now: Instant) -> Result<Drawing<S>, NoFrame> {
        let position = self.clock.as_ref().ok_or(NoFrame::Idle)?.position(now);
        let chunk = self
            .chunks
            .values()
            .filter(|c| c.start <= position)
            .max_by_key(|c| c.start)
            .ok_or(NoFrame::Idle)?;
        let segment = self.segments.get_mut(&chunk.segment).ok_or(NoFrame::Idle)?;
        let spoken = word_at(chunk, position).map(text_range);

        // Until a warming surface gives the first word where it should be, the
        // overlay shows the text, and the word being read is asked again.
        segment.retry_first_word(spoken.clone(), now);
        let window = segment.place.as_ref().map(|p| p.surface.window());
        let onscreen = window.as_ref().is_none_or(|w| w.onscreen);
        let rewritten = chunk.fallback == Some(FallbackReason::LlmRewrite);
        let word_wanted = match segment.mode(self.look.enabled, onscreen, rewritten) {
            Mode::InPlace { word } => word,
            Mode::Overlay(Fallback::WindowHidden) => return Err(NoFrame::Hidden),
            Mode::Overlay(_) => return Err(NoFrame::Fallback),
        };
        // In place means that the text is placed.
        let (Some(place), Some(window)) = (&mut segment.place, window) else {
            return Err(NoFrame::Fallback);
        };

        if let Some(frame) = window.frame
            && let Some(last) = self.last_window.replace(frame)
            && !last.same_place(&frame)
        {
            self.settle_until = Some(now + SETTLE);
            self.sentence = None;
        }
        let sentence = sentence_at(chunk, position).map(text_range);
        let word = spoken.filter(|_| word_wanted);
        let followed = match (&sentence, &word) {
            (Some(_), Some(word)) => {
                let key = (chunk.segment, word.clone());
                let redraw = self.look.style == HighlightStyle::Marker;
                match follow(&mut self.word, key, place, redraw, now) {
                    Ok(followed) => Some(followed),
                    Err(lost) => {
                        match lost {
                            Lost::TextChanged => {
                                tracing::debug!(
                                    "in-place highlight: the app's text changed under a word"
                                );
                                segment.text_changed();
                            }
                            Lost::Gone => segment.element_gone(),
                        }
                        return Err(lost.into());
                    }
                }
            }
            (Some(_), None) => {
                self.word = None;
                None
            }
            (None, _) => None,
        };
        if followed.as_ref().is_some_and(|f| f.moved) {
            self.settle_until = Some(now + SETTLE);
            self.sentence = None;
        }
        let sentence = sentence.ok_or(NoFrame::Idle)?;
        if self.settle_until.is_some_and(|until| now < until) {
            return Err(NoFrame::Settling);
        }
        self.settle_until = None;

        let key = (chunk.segment, sentence);
        let fresh = self.sentence.as_ref().is_some_and(|(k, _)| *k == key);
        if !fresh {
            // After a move the visible area changed too.
            place.refresh_bounds();
        }
        let colors = colors(self.look.color, self.look.appearance);
        let highlight = if word_wanted {
            // The word is the one highlight: the sentence is not measured, since
            // one query per word of it would hold the worker on a slow app.
            let highlight = match followed {
                None => Highlight::Gap,
                Some(followed) => Highlight::Word {
                    rect: followed
                        .rect
                        .filter(|rect| !window.occluded(rect))
                        .ok_or(NoFrame::Hidden)?,
                    mark: colors.word(self.look.style),
                    text: followed.text,
                },
            };
            self.sentence = Some((key, Vec::new()));
            highlight
        } else {
            // Nothing else says that what is looked for on the screen moved.
            let is_measured = fresh && !place.surface.looks();
            let lines = match self.sentence.take().filter(|_| is_measured) {
                Some((_, lines)) => lines,
                None => match place.lines(key.1.clone()) {
                    Ok(lines) => lines,
                    Err(_) => {
                        segment.element_gone();
                        return Err(NoFrame::Fallback);
                    }
                },
            };
            let (_, lines) = self.sentence.insert((key, lines));
            if lines.is_empty() || lines.iter().any(|line| window.occluded(line)) {
                return Err(NoFrame::Hidden);
            }
            Highlight::Sentence {
                lines: lines.clone(),
                fill: colors.fill,
            }
        };
        Ok(Drawing {
            highlight,
            window: place.surface.window_ref(),
            scale: place.bounds.scale,
        })
    }
}
