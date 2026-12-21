//! Follows a read and decides, every tick, what the in-place panel draws.
//!
//! Platform-neutral: the source app's text is a [`TextSurface`] and the
//! panel and the overlay are a [`Platform`], so the whole state machine is
//! tested with fakes. The macOS side implements both on Accessibility and
//! an `NSPanel` (see `macos`).

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::time::{Duration, Instant};

use super::decide::{decide, Capture, Facts, Mode};
use super::display_map::{same_text, SelectionText};
use super::geometry::{group_lines, plausible, Bounds, Rect, Rgba, WordFont, WordMark, WordText};
use super::palette::{self, Surface};
use crate::settings::{WordHighlightColor, WordHighlightStyle};
use crate::timeline::{
    ChunkTimeline, FallbackReason, PlaybackState, ReadingEnded, ReadingProgress, ReadingSegment,
    TimedSpan,
};

/// After the source window or the text moves, the highlight stays hidden
/// until nothing moved for this long.
pub const SETTLE: Duration = Duration::from_millis(150);

/// A highlight that cannot be drawn for this long (the text scrolled out
/// of view, the window went to another Space) gives the text back to the
/// overlay until it can be drawn again.
pub const HIDDEN_FALLBACK: Duration = Duration::from_millis(1000);

/// The playback clock runs ahead of the last progress event by at most
/// this much (as `src/lib/reading/clock.ts` does).
const MAX_EXTRAPOLATION: Duration = Duration::from_millis(250);

/// While the strong marker redraws a word (paused on it, or a long word),
/// the app's text under it is checked again this often: an edit there
/// would otherwise stay hidden under the redrawn original.
pub const RECHECK: Duration = Duration::from_millis(500);

/// While a surface is warming up (a Chromium page turning on the mode that
/// gives word rectangles), the first word is asked again this often.
pub const WARMUP_RETRY: Duration = Duration::from_millis(200);

/// What a query to the source app can fail with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceError {
    /// The element holding the text no longer exists.
    Gone,
    /// No answer this time (a timeout, an error).
    Failed,
}

/// Where the source window is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowState {
    pub frame: Option<Rect>,
    /// False when minimized or on another Space.
    pub onscreen: bool,
}

/// The text of the source app around a selection. Ranges are UTF-16,
/// relative to the start of the selection.
pub trait TextSurface: Send {
    fn bounds(&self, range: Range<u32>) -> Result<Rect, SurfaceError>;
    fn string(&self, range: Range<u32>) -> Result<String, SurfaceError>;
    /// The font of a range, when the app says and it is one font through
    /// the range. The strong marker redraws the word in it.
    fn font(&self, _range: Range<u32>) -> Option<WordFont> {
        None
    }
    /// The element's frame, its visible part and the screens.
    fn bounds_context(&self) -> Bounds;
    fn window(&self) -> WindowState;
    fn window_id(&self) -> u32;
    /// Whether the app may still start giving the rectangles it does not
    /// give yet (a Chromium page turning on its complete accessibility
    /// mode). Until it stops warming up, a first word that is not where it
    /// should be is asked again, and the overlay shows the text meanwhile.
    fn warming(&self) -> bool {
        false
    }
}

/// How the selection of a segment was read, with the app's text when it
/// was read cleanly with a path to it.
pub struct Opened {
    pub capture: Capture,
    pub raw: Option<String>,
    pub surface: Option<Box<dyn TextSurface>>,
}

/// The look of the highlight, read from the settings at each segment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub enabled: bool,
    pub style: WordHighlightStyle,
    pub color: WordHighlightColor,
    pub surface: Surface,
}

/// What the panel shows.
#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::large_enum_variant)] // one at a time, sent once per frame
pub enum Paint {
    Hide,
    Draw {
        /// One rectangle per line of the sentence, AX coordinates.
        sentence: Vec<Rect>,
        /// The fill of the sentence's lines, only when no word is wanted
        /// (word highlight off, or a chunk rewritten by the LLM): with
        /// words, the word is the one highlight, and a gap between two
        /// words draws nothing.
        tint: Option<Rgba>,
        word: Option<(Rect, WordMark)>,
        /// The word as the app has it, in its font, for the strong marker.
        text: Option<WordText>,
        /// The panel is ordered right above this window.
        window_id: u32,
    },
}

/// The app around the controller.
pub trait Platform {
    /// How the selection of `segment` was read, and the app's text.
    fn open(&mut self, segment: &ReadingSegment) -> Opened;
    fn look(&self) -> Look;
    fn paint(&mut self, paint: Paint);
    /// The overlay shows only its controls (`true`) or the text.
    fn in_place_changed(&mut self, read_id: u64, active: bool);
}

struct Clock {
    played: u64,
    rate: u32,
    playing: bool,
    latency: u32,
    at: Instant,
}

impl Clock {
    fn position(&self, now: Instant) -> u64 {
        let mut position = self.played;
        if self.playing {
            let ahead = now
                .saturating_duration_since(self.at)
                .min(MAX_EXTRAPOLATION);
            position += (ahead.as_secs_f64() * f64::from(self.rate)) as u64;
        }
        position.saturating_sub(u64::from(self.latency))
    }
}

struct SegmentState {
    word_highlight: bool,
    capture: Capture,
    text: Option<SelectionText>,
    surface: Option<Box<dyn TextSurface>>,
    bounds: Bounds,
    /// The first word that maps to the app's text, checked when the
    /// segment begins.
    first_word: Option<Range<u32>>,
    first_word_plausible: bool,
    /// When the first word is asked again, while the surface warms up.
    retry_at: Option<Instant>,
    verified: bool,
    element_alive: bool,
}

impl SegmentState {
    fn facts(&self, look: &Look, window_visible: bool, chunk_rewritten: bool) -> Facts {
        Facts {
            enabled: look.enabled,
            capture: self.capture,
            mapped: self.text.is_some(),
            first_word_plausible: self.first_word_plausible,
            verified: self.verified,
            element_alive: self.element_alive,
            window_visible,
            chunk_rewritten,
            word_highlight: self.word_highlight,
        }
    }

    /// The rectangle of a display range, checked, or why not.
    fn rect(&self, display: Range<u32>) -> Result<Option<Rect>, SurfaceError> {
        Ok(self.rect_clipped(display)?.map(|(r, _)| r))
    }

    /// The rectangle of a display range, checked, and whether the visible
    /// area cut it (a line half scrolled out of view).
    fn rect_clipped(&self, display: Range<u32>) -> Result<Option<(Rect, bool)>, SurfaceError> {
        let (Some(text), Some(surface)) = (&self.text, &self.surface) else {
            return Ok(None);
        };
        let Some(raw) = text.raw_range(display) else {
            return Ok(None);
        };
        let r = surface.bounds(raw)?;
        // Against the visible area itself, not the slack `plausible`
        // allows around it: a word a point past the edge is cut.
        let clipped = self
            .bounds
            .visible
            .is_some_and(|v| v.intersection(&r).is_none_or(|i| !i.same_place(&r)));
        Ok(plausible(r, &self.bounds).ok().map(|cut| (cut, clipped)))
    }

    /// Checks that a word is where it should be and still is the selected
    /// text, which lets the highlight be drawn in place.
    fn check_first_word(&mut self, word: Range<u32>) {
        match self.rect(word.clone()) {
            Ok(Some(_)) => self.first_word_plausible = true,
            Ok(None) => {}
            Err(SurfaceError::Gone) => self.element_alive = false,
            Err(SurfaceError::Failed) => {}
        }
        if self.first_word_plausible {
            match self.verify(word) {
                Ok(ok) => self.verified = ok,
                Err(SurfaceError::Gone) => self.element_alive = false,
                // A surface still warming up may not answer while it
                // rebuilds: the word is asked again, not given up on.
                Err(SurfaceError::Failed) if self.surface.as_ref().is_some_and(|s| s.warming()) => {
                    self.first_word_plausible = false
                }
                Err(SurfaceError::Failed) => self.verified = false,
            }
        }
    }

    /// Asks again for a word, `probe` or the first one, while the surface
    /// warms up and no word was where it should be yet.
    fn retry_first_word(&mut self, probe: Option<Range<u32>>, now: Instant) {
        let warming = self.surface.as_ref().is_some_and(|s| s.warming());
        if self.first_word_plausible
            || !self.element_alive
            || !warming
            || self.retry_at.is_some_and(|at| now < at)
        {
            return;
        }
        self.retry_at = Some(now + WARMUP_RETRY);
        let mapped = |r: &Range<u32>| {
            self.text
                .as_ref()
                .is_some_and(|t| t.raw_range(r.clone()).is_some())
        };
        let Some(word) = probe.filter(mapped).or_else(|| self.first_word.clone()) else {
            return;
        };
        // What the app exposes changed with the mode: its visible area too.
        if let Some(surface) = &self.surface {
            self.bounds = surface.bounds_context();
        }
        self.check_first_word(word);
        if self.first_word_plausible {
            log::debug!("In-place highlight: the app now gives word rectangles");
        }
    }

    /// Whether the app still holds the selected text at a display range.
    fn verify(&self, display: Range<u32>) -> Result<bool, SurfaceError> {
        Ok(self.check(display)?.is_some())
    }

    /// The app's text at a display range when it still is the selected
    /// text (empty for a label of the renderer, which has none), `None`
    /// when it changed.
    fn check(&self, display: Range<u32>) -> Result<Option<String>, SurfaceError> {
        let (Some(text), Some(surface)) = (&self.text, &self.surface) else {
            return Ok(None);
        };
        let Some(raw) = text.raw_range(display) else {
            return Ok(Some(String::new()));
        };
        let app = surface.string(raw.clone())?;
        Ok(same_text(&app, text.raw_text(raw)).then_some(app))
    }

    /// The word at a display range as the app draws it: its text and font.
    fn word_text(&self, display: Range<u32>, app_text: String) -> Option<WordText> {
        if app_text.trim().is_empty() {
            return None;
        }
        let raw = self.text.as_ref()?.raw_range(display)?;
        let font = self.surface.as_ref()?.font(raw)?;
        Some(WordText {
            text: app_text,
            font,
        })
    }
}

struct ReadState {
    read_id: u64,
    segments: HashMap<u32, SegmentState>,
    chunks: BTreeMap<u32, ChunkTimeline>,
    clock: Option<Clock>,
    look: Look,
    /// What the overlay was last told.
    active: Option<bool>,
    last_word: Option<(u32, Range<u32>)>,
    last_word_rect: Option<Rect>,
    /// The current word's text and font, asked when the word changes and
    /// again at each recheck, so a new font on the same word shows.
    last_word_text: Option<WordText>,
    /// When the app's text under the current word was last checked.
    word_checked_at: Option<Instant>,
    /// The last recheck got no answer: the redraw stops until one comes.
    word_unanswered: bool,
    last_window: Option<Rect>,
    settle_until: Option<Instant>,
    hidden_since: Option<Instant>,
    /// The lines of the sentence on screen, until something moves.
    sentence_lines: Option<(SentenceKey, Vec<Rect>)>,
    painted: bool,
}

/// Follows one read at a time.
pub struct Controller<P: Platform> {
    platform: P,
    read: Option<ReadState>,
}

/// The span of `spans` that holds `position`, in a chunk that starts at
/// `chunk_start` and ends at `chunk_end`. A span with no end lasts until
/// the next one starts (or the chunk ends). `last_started`: the last one
/// that started, even if it ended (a sentence stays lit in the pause after
/// it).
fn active_span(
    spans: &[TimedSpan],
    chunk_start: u64,
    chunk_end: Option<u64>,
    position: u64,
    last_started: bool,
) -> Option<&TimedSpan> {
    let index = spans
        .iter()
        .rposition(|s| chunk_start + s.start <= position)?;
    let span = &spans[index];
    if last_started {
        return Some(span);
    }
    let end = span
        .end
        .map(|e| chunk_start + e)
        .or_else(|| spans.get(index + 1).map(|n| chunk_start + n.start))
        .or(chunk_end);
    match end {
        Some(end) if position >= end => None,
        _ => Some(span),
    }
}

impl<P: Platform> Controller<P> {
    pub fn new(platform: P) -> Self {
        Self {
            platform,
            read: None,
        }
    }

    #[cfg(test)]
    pub fn platform(&self) -> &P {
        &self.platform
    }

    /// Whether a read is being followed (the caller ticks only then).
    pub fn following(&self) -> bool {
        self.read.is_some()
    }

    pub fn on_segment(&mut self, segment: &ReadingSegment) {
        if self.read.as_ref().map(|r| r.read_id) != Some(segment.read_id) {
            self.platform.paint(Paint::Hide);
            self.read = Some(ReadState {
                read_id: segment.read_id,
                segments: HashMap::new(),
                chunks: BTreeMap::new(),
                clock: None,
                look: self.platform.look(),
                active: None,
                last_word: None,
                last_word_rect: None,
                last_word_text: None,
                word_checked_at: None,
                word_unanswered: false,
                last_window: None,
                settle_until: None,
                hidden_since: None,
                sentence_lines: None,
                painted: false,
            });
        }
        let look = self.platform.look();
        let opened = if look.enabled {
            self.platform.open(segment)
        } else {
            Opened {
                capture: Capture::Missing,
                raw: None,
                surface: None,
            }
        };
        let state = open_segment(segment, opened);
        let read = self.read.as_mut().expect("a read");
        read.look = look;
        let window_visible = state.surface.as_ref().is_none_or(|s| s.window().onscreen);
        let mode = decide(&state.facts(&look, window_visible, false));
        log::debug!(
            "In-place highlight: read {} segment {}: {:?}",
            segment.read_id,
            segment.segment,
            mode
        );
        read.segments.insert(segment.segment, state);
        self.set_active(matches!(mode, Mode::InPlace { .. }));
    }

    pub fn on_chunk(&mut self, chunk: &ChunkTimeline) {
        let Some(read) = self.read.as_mut().filter(|r| r.read_id == chunk.read_id) else {
            return;
        };
        let newer = read
            .chunks
            .get(&chunk.chunk)
            .is_none_or(|old| old.revision <= chunk.revision);
        if newer {
            read.chunks.insert(chunk.chunk, chunk.clone());
        }
    }

    pub fn on_progress(&mut self, progress: &ReadingProgress, now: Instant) {
        let Some(read) = self.read.as_mut().filter(|r| r.read_id == progress.read_id) else {
            return;
        };
        read.clock = Some(Clock {
            played: progress.played,
            rate: progress.sample_rate,
            playing: progress.state == PlaybackState::Playing,
            latency: progress.latency_samples,
            at: now,
        });
    }

    pub fn on_ended(&mut self, ended: &ReadingEnded) {
        if self.read.as_ref().map(|r| r.read_id) == Some(ended.read_id) {
            self.platform.paint(Paint::Hide);
            self.read = None;
        }
    }

    fn set_active(&mut self, active: bool) {
        let Some(read) = self.read.as_mut() else {
            return;
        };
        if read.active != Some(active) {
            read.active = Some(active);
            self.platform.in_place_changed(read.read_id, active);
        }
    }

    fn hide(&mut self) {
        if let Some(read) = self.read.as_mut() {
            if read.painted {
                read.painted = false;
                self.platform.paint(Paint::Hide);
            }
        }
    }

    /// Draws the moment `now` of the read.
    pub fn tick(&mut self, now: Instant) {
        let Some(outcome) = self.read.as_mut().map(|read| frame(read, now)) else {
            return;
        };
        match outcome {
            Frame::Idle => self.hide(),
            Frame::Fallback => {
                self.hide();
                self.set_active(false);
            }
            Frame::Settling => {
                self.hide();
            }
            Frame::Hidden => {
                self.hide();
                let read = self.read.as_mut().expect("a read");
                let since = *read.hidden_since.get_or_insert(now);
                if now.saturating_duration_since(since) >= HIDDEN_FALLBACK {
                    self.set_active(false);
                }
            }
            Frame::Draw(paint) => {
                let read = self.read.as_mut().expect("a read");
                read.hidden_since = None;
                read.painted = true;
                self.platform.paint(paint);
                self.set_active(true);
            }
        }
    }
}

/// The state of a segment that just began, with the first word checked.
fn open_segment(segment: &ReadingSegment, opened: Opened) -> SegmentState {
    let Opened {
        capture,
        raw,
        surface,
    } = opened;
    let text = match (capture, &raw) {
        (Capture::Anchored, Some(raw)) => SelectionText::new(raw, &segment.display_text),
        _ => None,
    };
    let bounds = surface
        .as_ref()
        .map(|s| s.bounds_context())
        .unwrap_or_default();
    let mut state = SegmentState {
        word_highlight: segment.word_highlight,
        capture,
        text,
        surface,
        bounds,
        first_word: None,
        first_word_plausible: false,
        retry_at: None,
        verified: true,
        element_alive: true,
    };
    // The first word that maps to the app's text must be where it should.
    let first = state.text.as_ref().and_then(|t| {
        let mut from = segment.spoken_from;
        loop {
            let word = t.first_word(from)?;
            if t.raw_range(word.clone()).is_some() {
                return Some(word);
            }
            from = word.end;
        }
    });
    if let Some(word) = first {
        state.first_word = Some(word.clone());
        state.check_first_word(word);
    }
    state
}

/// A sentence: its segment and its range in the display text.
type SentenceKey = (u32, Range<u32>);

// One frame at a time, made and drawn at once: boxing the drawn one would
// only add an allocation per frame.
#[allow(clippy::large_enum_variant)]
enum Frame {
    /// Nothing is being read now (before the first audio, between texts).
    Idle,
    /// The overlay shows the text.
    Fallback,
    /// Something moved, wait for it to stop.
    Settling,
    /// Cannot be drawn now (scrolled out of view, window hidden).
    Hidden,
    Draw(Paint),
}

fn frame(read: &mut ReadState, now: Instant) -> Frame {
    let Some(position) = read.clock.as_ref().map(|c| c.position(now)) else {
        return Frame::Idle;
    };
    let Some(chunk) = read
        .chunks
        .values()
        .filter(|c| c.start <= position)
        .max_by_key(|c| c.start)
        .cloned()
    else {
        return Frame::Idle;
    };
    let look = read.look;
    let Some(segment) = read.segments.get_mut(&chunk.segment) else {
        return Frame::Idle;
    };
    // Until a warming surface gives the first word where it should be, the
    // overlay shows the text, and the word being read is asked again.
    let probe = active_span(&chunk.words, chunk.start, chunk.end, position, false)
        .map(|w| w.text_start..w.text_end);
    segment.retry_first_word(probe, now);
    let window = segment.surface.as_ref().map(|s| s.window());
    let window_visible = window.is_none_or(|w| w.onscreen);
    let rewritten = chunk.fallback == Some(FallbackReason::LlmRewrite);
    let word_wanted = match decide(&segment.facts(&look, window_visible, rewritten)) {
        Mode::InPlace { word } => word,
        Mode::Overlay(why) => {
            return match why {
                super::decide::Fallback::WindowHidden => Frame::Hidden,
                _ => Frame::Fallback,
            };
        }
    };

    // The window moved or was resized: wait until it stops.
    if let Some(frame) = window.and_then(|w| w.frame) {
        if read
            .last_window
            .is_some_and(|last| !last.same_place(&frame))
        {
            read.settle_until = Some(now + SETTLE);
            read.sentence_lines = None;
        }
        read.last_window = Some(frame);
    }

    let Some(sentence) = active_span(&chunk.sentences, chunk.start, chunk.end, position, true)
    else {
        return Frame::Idle;
    };
    let sentence_range = sentence.text_start..sentence.text_end;
    let word = word_wanted
        .then(|| active_span(&chunk.words, chunk.start, chunk.end, position, false))
        .flatten()
        .cloned();

    // The word: checked against the selected text when it changes, and
    // asked where it is at every tick, which is how a scroll shows (its
    // rectangle moves while it stays the same word).
    let mut word_rect = None;
    let mut clipped = false;
    if let Some(word) = &word {
        let key = (chunk.segment, word.text_start..word.text_end);
        let changed = read.last_word.as_ref() != Some(&key);
        let recheck = !changed
            && (read.last_word_text.is_some() || read.word_unanswered)
            && read
                .word_checked_at
                .is_none_or(|at| now.saturating_duration_since(at) >= RECHECK);
        if changed || recheck {
            if changed {
                read.last_word_text = None;
                read.word_unanswered = false;
            }
            read.word_checked_at = Some(now);
            match segment.check(key.1.clone()) {
                // The font only serves the marker: an underline draws no
                // text, and the query costs a slow app a few round trips.
                Ok(Some(app_text)) if look.style == WordHighlightStyle::Marker => {
                    read.word_unanswered = false;
                    read.last_word_text = segment.word_text(key.1.clone(), app_text);
                }
                Ok(Some(_)) => read.word_unanswered = false,
                Ok(None) => {
                    log::debug!("In-place highlight: the app's text changed under a word");
                    segment.verified = false;
                    return Frame::Fallback;
                }
                Err(SurfaceError::Gone) => {
                    segment.element_alive = false;
                    return Frame::Fallback;
                }
                // No answer: the text under the word cannot be vouched for,
                // so the word is not redrawn over it until one comes.
                Err(SurfaceError::Failed) => {
                    read.last_word_text = None;
                    read.word_unanswered = true;
                }
            }
        }
        match segment.rect_clipped(key.1.clone()) {
            Ok(found) => {
                // A word cut by the visible area keeps the translucent
                // marker: its text, centered in what is left of it, would
                // sit off the original.
                clipped = found.is_some_and(|(_, c)| c);
                let rect = found.map(|(r, _)| r);
                if !changed {
                    if let (Some(old), Some(new)) = (read.last_word_rect, rect) {
                        if !old.same_place(&new) {
                            read.settle_until = Some(now + SETTLE);
                            read.sentence_lines = None;
                        }
                    }
                }
                read.last_word_rect = rect;
                word_rect = rect.map(|r| (r, word.source));
            }
            Err(SurfaceError::Gone) => {
                segment.element_alive = false;
                return Frame::Fallback;
            }
            Err(SurfaceError::Failed) => {}
        }
        read.last_word = Some(key);
    } else {
        read.last_word = None;
        read.last_word_rect = None;
        read.last_word_text = None;
        read.word_unanswered = false;
    }

    if read.settle_until.is_some_and(|until| now < until) {
        return Frame::Settling;
    }
    read.settle_until = None;

    let colors = palette::colors(look.color, look.surface);
    let window_id = segment.surface.as_ref().map_or(0, |s| s.window_id());
    let key = (chunk.segment, sentence_range.clone());
    let fresh = read.sentence_lines.as_ref().map(|(k, _)| k) == Some(&key);
    if !fresh {
        // After a move the visible area changed too.
        if let Some(surface) = &segment.surface {
            segment.bounds = surface.bounds_context();
        }
    }

    // With a word, the word is the one highlight: the sentence is neither
    // drawn nor measured (one query per word of it would hold the worker on
    // a slow app). Between two timed words (a pause, punctuation) nothing
    // is drawn, rather than the sentence flashing in.
    if word_wanted {
        if word.is_some() && word_rect.is_none() {
            return Frame::Hidden;
        }
        read.sentence_lines = Some((key, Vec::new()));
        return Frame::Draw(Paint::Draw {
            sentence: Vec::new(),
            tint: None,
            word: word_rect.map(|(r, _source)| (r, colors.word(look.style))),
            text: read.last_word_text.clone().filter(|_| !clipped),
            window_id,
        });
    }

    if !fresh {
        let Some(text) = &segment.text else {
            return Frame::Fallback;
        };
        let mut rects = Vec::new();
        for w in text.words_in(sentence_range) {
            match segment.rect(w) {
                Ok(Some(r)) => rects.push(r),
                Ok(None) | Err(SurfaceError::Failed) => {}
                Err(SurfaceError::Gone) => {
                    segment.element_alive = false;
                    return Frame::Fallback;
                }
            }
        }
        read.sentence_lines = Some((key, group_lines(&rects)));
    }
    let lines = read
        .sentence_lines
        .as_ref()
        .map(|(_, l)| l.clone())
        .unwrap_or_default();
    if lines.is_empty() {
        return Frame::Hidden;
    }
    Frame::Draw(Paint::Draw {
        sentence: lines,
        tint: Some(colors.sentence()),
        word: None,
        text: None,
        window_id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline::{Granularity, ReadingEndReason, TimingSource, Utf16Index};
    use std::sync::{Arc, Mutex};

    /// A text laid out as a monospaced grid: each UTF-16 unit is 10 points
    /// wide, a line holds `per_line` units, lines are 20 apart.
    #[derive(Clone)]
    struct Grid {
        text: String,
        per_line: u32,
        origin: Rect,
        state: Arc<Mutex<GridState>>,
    }

    #[derive(Default)]
    struct GridState {
        offset_y: f64,
        window: Option<Rect>,
        offscreen: bool,
        gone: bool,
        replaced: Option<String>,
        /// The app gives no font for its text.
        no_font: bool,
        /// The app does not answer for its text.
        string_fails: bool,
        /// Every rectangle comes back empty at the element's corner, as a
        /// Chromium page's do before its complete accessibility mode.
        empty_rects: bool,
        /// The surface says it may still start giving rectangles.
        warming: bool,
    }

    impl Grid {
        fn new(text: &str) -> Self {
            Self {
                text: text.to_string(),
                per_line: 30,
                origin: Rect::new(100.0, 100.0, 300.0, 400.0),
                state: Arc::new(Mutex::new(GridState {
                    window: Some(Rect::new(90.0, 60.0, 400.0, 500.0)),
                    ..Default::default()
                })),
            }
        }
    }

    impl TextSurface for Grid {
        fn bounds(&self, range: Range<u32>) -> Result<Rect, SurfaceError> {
            let s = self.state.lock().unwrap();
            if s.gone {
                return Err(SurfaceError::Gone);
            }
            if s.empty_rects {
                return Ok(Rect::new(self.origin.x, self.origin.y, 0.0, 0.0));
            }
            let (line, col) = (range.start / self.per_line, range.start % self.per_line);
            let end_line = (range.end - 1) / self.per_line;
            let y = self.origin.y + f64::from(line) * 20.0 - s.offset_y;
            if end_line != line {
                // A range over a line break: one tall rectangle.
                return Ok(Rect::new(
                    self.origin.x,
                    y,
                    300.0,
                    f64::from(end_line - line + 1) * 20.0,
                ));
            }
            Ok(Rect::new(
                self.origin.x + f64::from(col) * 10.0,
                y,
                f64::from(range.end - range.start) * 10.0,
                16.0,
            ))
        }

        fn string(&self, range: Range<u32>) -> Result<String, SurfaceError> {
            let s = self.state.lock().unwrap();
            if s.gone {
                return Err(SurfaceError::Gone);
            }
            if s.string_fails {
                return Err(SurfaceError::Failed);
            }
            let text = s.replaced.clone().unwrap_or_else(|| self.text.clone());
            let idx = Utf16Index::new(&text);
            Ok(text[idx.to_byte(range.start)..idx.to_byte(range.end)].to_string())
        }

        fn font(&self, _range: Range<u32>) -> Option<WordFont> {
            (!self.state.lock().unwrap().no_font).then(|| WordFont {
                name: "Menlo-Regular".into(),
                size: 16.0,
                baseline: None,
            })
        }

        fn bounds_context(&self) -> Bounds {
            Bounds {
                element: Some(self.origin),
                visible: Some(self.origin),
                screens: vec![Rect::new(0.0, 0.0, 1440.0, 900.0)],
            }
        }

        fn window(&self) -> WindowState {
            let s = self.state.lock().unwrap();
            WindowState {
                frame: s.window,
                onscreen: !s.offscreen,
            }
        }

        fn window_id(&self) -> u32 {
            42
        }

        fn warming(&self) -> bool {
            self.state.lock().unwrap().warming
        }
    }

    #[derive(Default)]
    struct Recorder {
        paints: Vec<Paint>,
        active: Vec<bool>,
        capture: Option<Capture>,
        look: Option<Look>,
        grid: Option<Grid>,
    }

    impl Platform for Recorder {
        fn open(&mut self, segment: &ReadingSegment) -> Opened {
            let grid = self.grid.clone();
            Opened {
                capture: self.capture.unwrap_or(Capture::Anchored),
                raw: grid.as_ref().map(|_| segment.display_text.clone()),
                surface: grid.map(|g| Box::new(g) as Box<dyn TextSurface>),
            }
        }

        fn look(&self) -> Look {
            self.look.unwrap_or(Look {
                enabled: true,
                style: WordHighlightStyle::Marker,
                color: WordHighlightColor::Blue,
                surface: Surface::Light,
            })
        }

        fn paint(&mut self, paint: Paint) {
            self.paints.push(paint);
        }

        fn in_place_changed(&mut self, _read_id: u64, active: bool) {
            self.active.push(active);
        }
    }

    // 30 units per line: "Um dois tres quatro cinco seis" fills the first
    // line, so the sentence goes on to a second one with "sete.".
    const TEXT: &str = "Um dois tres quatro cinco seis sete. Oito nove.";

    fn segment(word_highlight: bool) -> ReadingSegment {
        ReadingSegment {
            read_id: 7,
            document_id: 7,
            segment: 0,
            display_text: TEXT.to_string(),
            spoken_from: 0,
            word_highlight,
        }
    }

    fn span(text: &str, start: u64, end: u64) -> TimedSpan {
        let at = TEXT.find(text).unwrap() as u32;
        TimedSpan {
            text_start: at,
            text_end: at + text.len() as u32,
            start,
            end: Some(end),
            source: TimingSource::Engine,
            granularity: Granularity::Word,
        }
    }

    fn chunk(fallback: Option<FallbackReason>) -> ChunkTimeline {
        let words = if fallback.is_some() {
            Vec::new()
        } else {
            vec![
                span("Um", 0, 100),
                span("dois", 100, 200),
                span("seis", 200, 300),
            ]
        };
        ChunkTimeline {
            read_id: 7,
            document_id: 7,
            segment: 0,
            chunk: 0,
            revision: 0,
            sample_rate: 1000,
            start: 0,
            end: Some(1000),
            text_start: 0,
            text_end: TEXT.len() as u32,
            sentences: vec![TimedSpan {
                granularity: Granularity::Sentence,
                ..span("Um dois tres quatro cinco seis sete.", 0, 1000)
            }],
            words,
            fallback,
        }
    }

    fn progress(played: u64, state: PlaybackState) -> ReadingProgress {
        ReadingProgress {
            read_id: 7,
            played,
            sample_rate: 1000,
            state,
            latency_samples: 0,
        }
    }

    struct Setup {
        c: Controller<Recorder>,
        grid: Grid,
        t0: Instant,
    }

    fn setup(recorder: Recorder, word_highlight: bool, fallback: Option<FallbackReason>) -> Setup {
        let grid = Grid::new(TEXT);
        let mut recorder = recorder;
        if recorder.grid.is_none() {
            recorder.grid = Some(grid.clone());
        }
        let grid = recorder.grid.clone().unwrap();
        let mut c = Controller::new(recorder);
        let t0 = Instant::now();
        c.on_segment(&segment(word_highlight));
        c.on_chunk(&chunk(fallback));
        Setup { c, grid, t0 }
    }

    /// Plays at `played` (paused, so the clock does not run) and ticks.
    fn at(s: &mut Setup, played: u64, after: Duration) -> Option<Paint> {
        let now = s.t0 + after;
        s.c.on_progress(&progress(played, PlaybackState::Paused), now);
        s.c.tick(now);
        s.c.platform().paints.last().cloned()
    }

    fn drawn_word(paint: &Option<Paint>) -> Option<Rect> {
        match paint {
            Some(Paint::Draw { word, .. }) => word.map(|(r, _)| r),
            _ => None,
        }
    }

    #[test]
    fn a_word_is_drawn_over_its_place_alone() {
        let mut s = setup(Recorder::default(), true, None);
        assert_eq!(s.c.platform().active, vec![true]);
        let paint = at(&mut s, 150, Duration::ZERO);
        let Some(Paint::Draw {
            sentence,
            tint,
            word,
            text,
            window_id,
        }) = paint
        else {
            panic!("drawn: {paint:?}");
        };
        // "dois" at units 3..7 of the first line.
        assert_eq!(word.unwrap().0, Rect::new(130.0, 100.0, 40.0, 16.0));
        // With the app's text and font, for the strong marker.
        let text = text.unwrap();
        assert_eq!(text.text, "dois");
        assert_eq!(text.font.name, "Menlo-Regular");
        assert_eq!(window_id, 42);
        // The word is the one highlight: the sentence is not measured.
        assert!(sentence.is_empty());
        assert!(tint.is_none());
        assert!(matches!(word.unwrap().1, WordMark::Fill { .. }));
    }

    #[test]
    fn a_word_with_no_font_from_the_app_keeps_the_translucent_marker() {
        let mut s = setup(Recorder::default(), true, None);
        s.grid.state.lock().unwrap().no_font = true;
        let paint = at(&mut s, 150, Duration::ZERO);
        let Some(Paint::Draw { word, text, .. }) = paint else {
            panic!("drawn: {paint:?}");
        };
        assert!(word.is_some());
        assert!(text.is_none());
    }

    #[test]
    fn the_word_text_follows_the_word_and_is_asked_once_per_word() {
        let mut s = setup(Recorder::default(), true, None);
        let first = at(&mut s, 50, Duration::ZERO);
        let Some(Paint::Draw { text, .. }) = first else {
            panic!("drawn: {first:?}");
        };
        assert_eq!(text.unwrap().text, "Um");
        // The font goes away mid word: the word keeps the text it had.
        s.grid.state.lock().unwrap().no_font = true;
        let same = at(&mut s, 60, Duration::from_millis(30));
        let Some(Paint::Draw { text, .. }) = same else {
            panic!("drawn: {same:?}");
        };
        assert_eq!(text.unwrap().text, "Um");
        // The next word asks again.
        let next = at(&mut s, 150, Duration::from_millis(60));
        let Some(Paint::Draw { text, .. }) = next else {
            panic!("drawn: {next:?}");
        };
        assert!(text.is_none());
    }

    #[test]
    fn an_edit_under_a_paused_word_is_caught_by_the_recheck() {
        let mut s = setup(Recorder::default(), true, None);
        assert!(matches!(
            at(&mut s, 50, Duration::ZERO),
            Some(Paint::Draw { text: Some(_), .. })
        ));
        // Paused on "Um", the user types over it with a word as wide.
        s.grid.state.lock().unwrap().replaced = Some(TEXT.replacen("Um", "Xy", 1));
        // Before the recheck the redrawn word stays.
        assert!(matches!(
            at(&mut s, 50, Duration::from_millis(100)),
            Some(Paint::Draw { .. })
        ));
        // After it, the text goes back to the overlay.
        assert_eq!(
            at(&mut s, 50, RECHECK + Duration::from_millis(10)),
            Some(Paint::Hide)
        );
        assert_eq!(s.c.platform().active.last(), Some(&false));
    }

    #[test]
    fn a_recheck_with_no_answer_stops_the_redraw() {
        let mut s = setup(Recorder::default(), true, None);
        assert!(matches!(
            at(&mut s, 50, Duration::ZERO),
            Some(Paint::Draw { text: Some(_), .. })
        ));
        // Paused, the app stops answering for its text but not its bounds:
        // the word may have changed, so it is not redrawn.
        s.grid.state.lock().unwrap().string_fails = true;
        let next = at(&mut s, 50, RECHECK + Duration::from_millis(10));
        let Some(Paint::Draw { text, .. }) = next else {
            panic!("drawn: {next:?}");
        };
        assert!(text.is_none());
        // The app answers again: the next recheck brings the redraw back,
        // and still catches an edit after that.
        s.grid.state.lock().unwrap().string_fails = false;
        assert!(matches!(
            at(&mut s, 50, RECHECK * 2 + Duration::from_millis(20)),
            Some(Paint::Draw { text: Some(_), .. })
        ));
        s.grid.state.lock().unwrap().replaced = Some(TEXT.replacen("Um", "Xy", 1));
        assert_eq!(
            at(&mut s, 50, RECHECK * 3 + Duration::from_millis(30)),
            Some(Paint::Hide)
        );
    }

    #[test]
    fn a_new_font_on_a_paused_word_shows_at_the_recheck() {
        let mut s = setup(Recorder::default(), true, None);
        assert!(matches!(
            at(&mut s, 50, Duration::ZERO),
            Some(Paint::Draw { text: Some(_), .. })
        ));
        // Paused, the user sets the word in a font the app cannot name.
        s.grid.state.lock().unwrap().no_font = true;
        let next = at(&mut s, 50, RECHECK + Duration::from_millis(10));
        let Some(Paint::Draw { text, .. }) = next else {
            panic!("drawn: {next:?}");
        };
        assert!(text.is_none());
    }

    #[test]
    fn an_underline_asks_for_no_font() {
        let recorder = Recorder {
            look: Some(Look {
                enabled: true,
                style: WordHighlightStyle::Underline,
                color: WordHighlightColor::Yellow,
                surface: Surface::Light,
            }),
            ..Default::default()
        };
        let mut s = setup(recorder, true, None);
        let paint = at(&mut s, 150, Duration::ZERO);
        let Some(Paint::Draw { word, text, .. }) = paint else {
            panic!("drawn: {paint:?}");
        };
        assert!(matches!(word.unwrap().1, WordMark::Bar { .. }));
        assert!(text.is_none());
    }

    #[test]
    fn a_word_half_scrolled_out_keeps_the_translucent_marker() {
        let mut s = setup(Recorder::default(), true, None);
        assert!(matches!(
            at(&mut s, 50, Duration::ZERO),
            Some(Paint::Draw { text: Some(_), .. })
        ));
        // "Um" scrolls 5 points up, past the top of the visible area.
        s.grid.state.lock().unwrap().offset_y = 5.0;
        at(&mut s, 60, Duration::from_millis(30));
        let paint = at(&mut s, 70, Duration::from_millis(400));
        let Some(Paint::Draw { word, text, .. }) = paint else {
            panic!("drawn: {paint:?}");
        };
        // Cut at the visible area, 2 points of slack above it.
        assert_eq!(word.unwrap().0.h, 13.0);
        assert!(text.is_none());
    }

    #[test]
    fn word_highlight_off_draws_only_the_sentence_split_per_line() {
        let mut s = setup(Recorder::default(), false, None);
        let paint = at(&mut s, 150, Duration::ZERO);
        let Some(Paint::Draw {
            sentence,
            tint,
            word,
            ..
        }) = paint
        else {
            panic!("drawn: {paint:?}");
        };
        assert!(word.is_none());
        assert!(tint.is_some());
        // The sentence crosses the line break: two rectangles, not one.
        assert_eq!(sentence.len(), 2);
        assert_eq!(sentence[0].y, 100.0);
        assert_eq!(sentence[1].y, 120.0);
    }

    #[test]
    fn a_rewritten_chunk_lights_only_its_sentence() {
        let mut s = setup(Recorder::default(), true, Some(FallbackReason::LlmRewrite));
        let paint = at(&mut s, 150, Duration::ZERO);
        let Some(Paint::Draw { sentence, word, .. }) = paint else {
            panic!("drawn: {paint:?}");
        };
        assert!(word.is_none());
        assert_eq!(sentence.len(), 2);
        assert_eq!(s.c.platform().active, vec![true]);
    }

    #[test]
    fn a_copied_selection_stays_in_the_overlay() {
        let recorder = Recorder {
            capture: Some(Capture::Copy),
            ..Default::default()
        };
        let mut s = setup(recorder, true, None);
        assert_eq!(s.c.platform().active, vec![false]);
        at(&mut s, 150, Duration::ZERO);
        assert!(!s
            .c
            .platform()
            .paints
            .iter()
            .any(|p| matches!(p, Paint::Draw { .. })));
    }

    #[test]
    fn the_setting_off_never_opens_the_app() {
        let recorder = Recorder {
            look: Some(Look {
                enabled: false,
                style: WordHighlightStyle::Underline,
                color: WordHighlightColor::Blue,
                surface: Surface::Dark,
            }),
            ..Default::default()
        };
        let s = setup(recorder, true, None);
        assert_eq!(s.c.platform().active, vec![false]);
    }

    #[test]
    fn an_implausible_first_word_falls_back_at_once() {
        let grid = Grid::new(TEXT);
        // The element is far from where the words land.
        let grid = Grid {
            origin: Rect::new(100.0, 100.0, 300.0, 400.0),
            ..grid
        };
        grid.state.lock().unwrap().offset_y = 5000.0;
        let recorder = Recorder {
            grid: Some(grid),
            ..Default::default()
        };
        let s = setup(recorder, true, None);
        assert_eq!(s.c.platform().active, vec![false]);
    }

    #[test]
    fn the_app_text_changing_under_a_word_falls_back() {
        let mut s = setup(Recorder::default(), true, None);
        assert!(drawn_word(&at(&mut s, 50, Duration::ZERO)).is_some());
        s.grid.state.lock().unwrap().replaced =
            Some("Um XXXX tres quatro cinco seis sete. Oito nove.".into());
        at(&mut s, 150, Duration::from_millis(30));
        assert_eq!(s.c.platform().active, vec![true, false]);
        assert_eq!(s.c.platform().paints.last(), Some(&Paint::Hide));
    }

    #[test]
    fn the_element_gone_falls_back() {
        let mut s = setup(Recorder::default(), true, None);
        at(&mut s, 50, Duration::ZERO);
        s.grid.state.lock().unwrap().gone = true;
        at(&mut s, 60, Duration::from_millis(30));
        assert_eq!(s.c.platform().active, vec![true, false]);
    }

    #[test]
    fn a_scroll_hides_the_highlight_until_it_settles() {
        let mut s = setup(Recorder::default(), true, None);
        assert!(drawn_word(&at(&mut s, 150, Duration::ZERO)).is_some());
        // Same word, its rectangle moved: scrolled.
        s.grid.state.lock().unwrap().offset_y = -10.0;
        assert_eq!(
            at(&mut s, 150, Duration::from_millis(30)),
            Some(Paint::Hide)
        );
        // Still within the settle time.
        let paints = s.c.platform().paints.len();
        at(&mut s, 150, Duration::from_millis(100));
        assert_eq!(s.c.platform().paints.len(), paints);
        // Settled: drawn at the new place.
        let word = drawn_word(&at(&mut s, 150, Duration::from_millis(200))).unwrap();
        assert_eq!(word.y, 110.0);
        // The overlay was never told to show the text.
        assert_eq!(s.c.platform().active, vec![true]);
    }

    #[test]
    fn a_window_move_hides_the_highlight_until_it_settles() {
        let mut s = setup(Recorder::default(), true, None);
        at(&mut s, 150, Duration::ZERO);
        s.grid.state.lock().unwrap().window = Some(Rect::new(95.0, 60.0, 400.0, 500.0));
        assert_eq!(
            at(&mut s, 150, Duration::from_millis(30)),
            Some(Paint::Hide)
        );
        assert!(drawn_word(&at(&mut s, 150, Duration::from_millis(200))).is_some());
    }

    #[test]
    fn a_window_on_another_space_hides_then_gives_the_text_back() {
        let mut s = setup(Recorder::default(), true, None);
        at(&mut s, 150, Duration::ZERO);
        s.grid.state.lock().unwrap().offscreen = true;
        assert_eq!(
            at(&mut s, 150, Duration::from_millis(30)),
            Some(Paint::Hide)
        );
        assert_eq!(s.c.platform().active, vec![true]);
        at(&mut s, 150, Duration::from_millis(1100));
        assert_eq!(s.c.platform().active, vec![true, false]);
        // Back on screen: drawn again, and the overlay hides the text.
        s.grid.state.lock().unwrap().offscreen = false;
        assert!(drawn_word(&at(&mut s, 150, Duration::from_millis(1200))).is_some());
        assert_eq!(s.c.platform().active, vec![true, false, true]);
    }

    #[test]
    fn the_end_of_the_read_hides_the_panel() {
        let mut s = setup(Recorder::default(), true, None);
        at(&mut s, 150, Duration::ZERO);
        s.c.on_ended(&ReadingEnded {
            read_id: 7,
            reason: ReadingEndReason::Finished,
        });
        assert_eq!(s.c.platform().paints.last(), Some(&Paint::Hide));
        assert!(!s.c.following());
    }

    #[test]
    fn the_clock_runs_ahead_while_playing_up_to_a_limit() {
        let t0 = Instant::now();
        let clock = Clock {
            played: 1000,
            rate: 1000,
            playing: true,
            latency: 100,
            at: t0,
        };
        assert_eq!(clock.position(t0 + Duration::from_millis(100)), 1000);
        assert_eq!(clock.position(t0 + Duration::from_secs(5)), 1150);
        let paused = Clock {
            playing: false,
            ..clock
        };
        assert_eq!(paused.position(t0 + Duration::from_secs(5)), 900);
    }

    #[test]
    fn a_word_lasts_until_its_end_and_a_sentence_until_the_next() {
        let spans = vec![span("Um", 0, 100), span("dois", 150, 200)];
        assert!(active_span(&spans, 1000, None, 1120, false).is_none());
        assert_eq!(
            active_span(&spans, 1000, None, 1120, true).map(|s| s.start),
            Some(0)
        );
        assert!(active_span(&spans, 1000, None, 999, true).is_none());
    }

    /// A grid that gives empty rectangles, as a Chromium page does until it
    /// turns on its complete accessibility mode, warming up or not.
    fn chromium_grid(warming: bool) -> Grid {
        let grid = Grid::new(TEXT);
        {
            let mut s = grid.state.lock().unwrap();
            s.empty_rects = true;
            s.warming = warming;
        }
        grid
    }

    #[test]
    fn a_warming_surface_shows_the_text_until_its_first_word_is_placed() {
        let grid = chromium_grid(true);
        let recorder = Recorder {
            grid: Some(grid.clone()),
            ..Default::default()
        };
        let mut s = setup(recorder, true, None);
        assert_eq!(s.c.platform().active, vec![false]);
        assert_eq!(at(&mut s, 50, Duration::from_millis(30)), Some(Paint::Hide));
        assert_eq!(s.c.platform().active, vec![false]);

        // The mode applies: the next retry finds the word being read.
        grid.state.lock().unwrap().empty_rects = false;
        let paint = at(&mut s, 150, Duration::from_millis(30) + WARMUP_RETRY);
        assert_eq!(
            drawn_word(&paint),
            Some(Rect::new(130.0, 100.0, 40.0, 16.0))
        );
        assert_eq!(s.c.platform().active, vec![false, true]);
    }

    #[test]
    fn a_warming_surface_is_asked_again_only_now_and_then() {
        let grid = chromium_grid(true);
        let recorder = Recorder {
            grid: Some(grid.clone()),
            ..Default::default()
        };
        let mut s = setup(recorder, true, None);
        at(&mut s, 50, Duration::from_millis(10));
        grid.state.lock().unwrap().empty_rects = false;
        // Too soon after the last retry: still the overlay.
        at(&mut s, 50, Duration::from_millis(40));
        assert_eq!(s.c.platform().active, vec![false]);
        at(&mut s, 50, Duration::from_millis(10) + WARMUP_RETRY);
        assert_eq!(s.c.platform().active, vec![false, true]);
    }

    #[test]
    fn a_surface_that_is_not_warming_up_is_never_asked_again() {
        let grid = chromium_grid(false);
        let recorder = Recorder {
            grid: Some(grid.clone()),
            ..Default::default()
        };
        let mut s = setup(recorder, true, None);
        grid.state.lock().unwrap().empty_rects = false;
        assert_eq!(at(&mut s, 50, Duration::from_secs(1)), Some(Paint::Hide));
        assert_eq!(s.c.platform().active, vec![false]);
    }

    #[test]
    fn a_surface_that_stops_warming_without_rectangles_stays_in_the_overlay() {
        let grid = chromium_grid(true);
        let recorder = Recorder {
            grid: Some(grid.clone()),
            ..Default::default()
        };
        let mut s = setup(recorder, true, None);
        at(&mut s, 50, Duration::from_millis(10));
        grid.state.lock().unwrap().warming = false;
        grid.state.lock().unwrap().empty_rects = false;
        assert_eq!(at(&mut s, 150, Duration::from_secs(1)), Some(Paint::Hide));
        assert_eq!(s.c.platform().active, vec![false]);
    }

    #[test]
    fn a_warming_surface_that_misses_the_text_check_is_asked_again() {
        let grid = chromium_grid(true);
        let recorder = Recorder {
            grid: Some(grid.clone()),
            ..Default::default()
        };
        let mut s = setup(recorder, true, None);
        at(&mut s, 50, Duration::from_millis(10));
        // Rectangles arrive, but the text query times out while the page
        // rebuilds.
        {
            let mut g = grid.state.lock().unwrap();
            g.empty_rects = false;
            g.string_fails = true;
        }
        at(&mut s, 50, Duration::from_millis(10) + WARMUP_RETRY);
        assert_eq!(s.c.platform().active, vec![false]);
        grid.state.lock().unwrap().string_fails = false;
        at(&mut s, 50, Duration::from_millis(10) + WARMUP_RETRY * 2);
        assert_eq!(s.c.platform().active, vec![false, true]);
    }

    #[test]
    fn a_warming_surface_whose_text_changed_falls_back_for_good() {
        let grid = chromium_grid(true);
        let recorder = Recorder {
            grid: Some(grid.clone()),
            ..Default::default()
        };
        let mut s = setup(recorder, true, None);
        at(&mut s, 50, Duration::from_millis(10));
        {
            let mut g = grid.state.lock().unwrap();
            g.empty_rects = false;
            g.replaced = Some(TEXT.replace("Um", "Xy"));
        }
        assert_eq!(at(&mut s, 50, Duration::from_secs(1)), Some(Paint::Hide));
        assert_eq!(at(&mut s, 50, Duration::from_secs(2)), Some(Paint::Hide));
        assert_eq!(s.c.platform().active, vec![false]);
    }

    #[test]
    fn rectangles_lost_mid_reading_give_the_text_back_for_the_rest_of_it() {
        // A Chromium page whose mode another app turned off: its surface
        // answers that the text is gone, and the highlight does not come
        // back even when the page answers again.
        let mut s = setup(Recorder::default(), true, None);
        assert!(drawn_word(&at(&mut s, 50, Duration::from_millis(10))).is_some());
        s.grid.state.lock().unwrap().gone = true;
        at(&mut s, 150, Duration::from_millis(100));
        assert_eq!(s.c.platform().active, vec![true, false]);
        s.grid.state.lock().unwrap().gone = false;
        assert_eq!(at(&mut s, 250, Duration::from_secs(2)), Some(Paint::Hide));
        assert_eq!(s.c.platform().active, vec![true, false]);
    }
}
