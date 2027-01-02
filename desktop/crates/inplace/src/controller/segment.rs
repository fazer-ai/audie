//! One segment of the read: its text in the source app, checked before it is
//! drawn over.

use std::ops::Range;
use std::time::{Duration, Instant};

use audie_timeline::ReadingSegment;
use audie_user_text::UserText;

use super::Source;
use crate::decide::{Capture, Facts, Mode, decide};
use crate::display_map::{SelectionText, same_text};
use crate::ink::WordText;
use crate::plausible::{Bounds, group_lines, plausible};
use crate::space::{Rect, Space};
use crate::surface::{SurfaceError, TextSurface};

/// While a surface is warming up (a Chromium page turning on the mode that
/// gives word rectangles), the first word is asked again this often.
pub(super) const WARMUP_RETRY: Duration = Duration::from_millis(200);

/// Where the segment's text is in the source app.
pub(super) struct Place<S: Space> {
    text: SelectionText,
    pub(super) surface: Box<dyn TextSurface<S>>,
    pub(super) bounds: Bounds<S>,
}

/// A word's rectangle, cut to what shows of it.
pub(super) struct Found<S: Space> {
    pub(super) rect: Rect<S>,
    /// The visible area cut it (a line half scrolled out of view).
    pub(super) clipped: bool,
}

impl<S: Space> Place<S> {
    /// The checked rectangle of a display range, `None` when it cannot be
    /// drawn over.
    pub(super) fn find(&self, display: Range<u32>) -> Result<Option<Found<S>>, SurfaceError> {
        let Some(raw) = self.text.raw_range(display) else {
            return Ok(None);
        };
        let r = self.surface.bounds(raw)?;
        // Against the visible area itself, not the slack `plausible` allows
        // around it: a word a point past the edge is cut.
        let clipped = self
            .bounds
            .visible
            .is_some_and(|v| v.intersection(&r).is_none_or(|i| !i.same_place(&r)));
        Ok(plausible(r, &self.bounds)
            .ok()
            .map(|rect| Found { rect, clipped }))
    }

    /// The app's text at a display range when it still is the selected text
    /// (empty for a label of the renderer, which has none), `None` when it
    /// changed.
    pub(super) fn check(&self, display: Range<u32>) -> Result<Option<String>, SurfaceError> {
        let Some(raw) = self.text.raw_range(display) else {
            return Ok(Some(String::new()));
        };
        let app = self.surface.string(raw.clone())?;
        Ok(same_text(&app, self.text.raw_text(raw)).then_some(app))
    }

    /// The word at a display range as the app draws it: `app_text`, which is
    /// what [`check`](Self::check) answered for it, and its font.
    pub(super) fn word_text(&self, display: Range<u32>, app_text: &str) -> Option<WordText> {
        if app_text.trim().is_empty() {
            return None;
        }
        let font = self.surface.font(self.text.raw_range(display)?)?;
        Some(WordText {
            text: UserText::new(app_text),
            font,
        })
    }

    /// One rectangle per line of a display range. A word the app does not
    /// answer for is left out, and there is none when the text is looked for on
    /// the screen and is not all there.
    pub(super) fn lines(&self, display: Range<u32>) -> Result<Vec<Rect<S>>, SurfaceError> {
        if self.surface.looks() {
            let words = self.text.words_in(display).into_iter();
            let words: Vec<_> = words.filter_map(|it| self.text.raw_range(it)).collect();
            let rects = self.surface.in_sight(&words).unwrap_or_default();
            let rects = rects
                .into_iter()
                .filter_map(|it| plausible(it, &self.bounds).ok());
            return Ok(group_lines(&rects.collect::<Vec<_>>()));
        }
        let mut rects = Vec::new();
        for word in self.text.words_in(display) {
            match self.find(word) {
                Ok(found) => rects.extend(found.map(|f| f.rect)),
                Err(SurfaceError::Failed) => {}
                Err(SurfaceError::Gone) => return Err(SurfaceError::Gone),
            }
        }
        Ok(group_lines(&rects))
    }

    fn maps(&self, display: &Range<u32>) -> bool {
        self.text.raw_range(display.clone()).is_some()
    }

    /// The first word from `from` on that the app has. A label the renderer
    /// added is not in it.
    fn first_word(&self, mut from: u32) -> Option<Range<u32>> {
        loop {
            let word = self.text.first_word(from)?;
            if self.maps(&word) {
                return Some(word);
            }
            from = word.end;
        }
    }

    /// What the app exposes changes as it moves, scrolls or warms up.
    pub(super) fn refresh_bounds(&mut self) {
        self.bounds = self.surface.bounds_context();
    }
}

pub(super) struct Segment<S: Space> {
    word_highlight: bool,
    capture: Capture,
    /// `None` when the text is not placed or does not map to the app's.
    pub(super) place: Option<Place<S>>,
    /// The first word that maps to the app's text, checked when the segment
    /// begins.
    first_word: Option<Range<u32>>,
    first_word_plausible: bool,
    /// When the first word is asked again, while the surface warms up.
    retry_at: Option<Instant>,
    verified: bool,
    element_alive: bool,
}

impl<S: Space> Segment<S> {
    /// The state of a segment that just began, with its first word checked:
    /// that is what lets the highlight be drawn in place from the start.
    pub(super) fn open(segment: &ReadingSegment, source: Source<S>) -> Self {
        let capture = source.capture();
        let place = match source {
            Source::Anchored { raw, surface } => {
                SelectionText::new(raw.expose(), &segment.display_text).map(|text| Place {
                    text,
                    bounds: surface.bounds_context(),
                    surface,
                })
            }
            Source::Missing | Source::Copy | Source::NoPath => None,
        };
        let first_word = place
            .as_ref()
            .and_then(|p| p.first_word(segment.spoken_from));
        let mut state = Self {
            word_highlight: segment.word_highlight,
            capture,
            place,
            first_word: first_word.clone(),
            first_word_plausible: false,
            retry_at: None,
            verified: true,
            element_alive: true,
        };
        if let Some(word) = first_word {
            state.check_first_word(word);
        }
        state
    }

    /// How a moment of the segment is shown.
    pub(super) fn mode(&self, enabled: bool, window_visible: bool, chunk_rewritten: bool) -> Mode {
        decide(&Facts {
            enabled,
            capture: self.capture,
            mapped: self.place.is_some(),
            first_word_plausible: self.first_word_plausible,
            verified: self.verified,
            element_alive: self.element_alive,
            window_visible,
            chunk_rewritten,
            word_highlight: self.word_highlight,
        })
    }

    /// Whether the source window shows, as far as it is known.
    pub(super) fn window_visible(&self) -> bool {
        self.place
            .as_ref()
            .is_none_or(|p| p.surface.window().onscreen)
    }

    /// The app's text is not the selected one anymore: the segment goes back to
    /// the overlay for good.
    pub(super) fn text_changed(&mut self) {
        self.verified = false;
    }

    /// The element that held the text is gone, for good too.
    pub(super) fn element_gone(&mut self) {
        self.element_alive = false;
    }

    /// Checks that a word is where it should be and still is the selected text.
    fn check_first_word(&mut self, word: Range<u32>) {
        let Some(place) = &self.place else {
            return;
        };
        match place.find(word.clone()) {
            Ok(Some(_)) => {}
            Ok(None) | Err(SurfaceError::Failed) => return,
            Err(SurfaceError::Gone) => {
                self.element_alive = false;
                return;
            }
        }
        self.first_word_plausible = true;
        match place.check(word) {
            Ok(text) => self.verified = text.is_some(),
            Err(SurfaceError::Gone) => self.element_alive = false,
            // A surface still warming up may not answer while it rebuilds: the
            // word is asked again, not given up on.
            Err(SurfaceError::Failed) if place.surface.warming() => {
                self.first_word_plausible = false;
            }
            Err(SurfaceError::Failed) => self.verified = false,
        }
    }

    /// Asks again for a word, `probe` or the first one, while the surface warms
    /// up and no word was where it should be yet. Whether it is now.
    pub(super) fn retry_first_word(&mut self, probe: Option<Range<u32>>, now: Instant) -> bool {
        let Some(place) = &mut self.place else {
            return false;
        };
        if self.first_word_plausible
            || !self.element_alive
            || !place.surface.warming()
            || self.retry_at.is_some_and(|at| now < at)
        {
            return false;
        }
        self.retry_at = Some(now + WARMUP_RETRY);
        let Some(word) = probe
            .filter(|word| place.maps(word))
            .or_else(|| self.first_word.clone())
        else {
            return false;
        };
        place.refresh_bounds();
        self.check_first_word(word);
        if self.first_word_plausible {
            tracing::info!("in-place highlight: the app now gives word rectangles");
        }
        self.first_word_plausible
    }
}
