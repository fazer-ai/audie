//! The controller over a fake app and a clock moved by hand.

mod fallback;
mod long_pause;
mod looking;
mod moving;
mod warming;
mod word;

use std::ops::Range;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use audie_timeline::{
    ChunkTimeline, FallbackReason, Granularity, PlaybackState, ReadingEndReason, ReadingEnded,
    ReadingProgress, ReadingSegment, TimedSpan, TimingSource, Utf16Index,
};
use audie_user_text::UserText;

use super::{Controller, Drawing, Look, Platform, Source};
use crate::ink::{WordFont, WordText};
use crate::layout::{Highlight, WordMark};
use crate::palette::{Appearance, HighlightColor, HighlightStyle};
use crate::plausible::Bounds;
use crate::space::{Rect, Scale, Stage};
use crate::surface::{SurfaceError, TextSurface, WindowRef, WindowState};

/// A text laid out as a monospaced grid: each UTF-16 unit is 10 wide, a line
/// holds `PER_LINE` units, lines are 20 apart.
#[derive(Clone)]
struct Grid {
    text: String,
    origin: Rect<Stage>,
    state: Arc<Mutex<GridState>>,
}

// 30 units per line: "Um dois tres quatro cinco seis" fills the first line, so
// the sentence goes on to a second one with "sete.".
const TEXT: &str = "Um dois tres quatro cinco seis sete. Oito nove.";
const PER_LINE: u32 = 30;

#[derive(Default)]
struct GridState {
    offset_y: f64,
    window: Option<Rect<Stage>>,
    offscreen: bool,
    occluders: Vec<Rect<Stage>>,
    scale: Scale,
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
    /// How many times the app was asked for its bounds.
    bounds_asked: u32,
    /// It looks at the screen, and can rest.
    looks: bool,
    /// What it looks for is not there.
    unseen: bool,
    /// The times it was told to rest (`true`) or to look again.
    rests: Vec<bool>,
}

impl Grid {
    fn new() -> Self {
        Self {
            text: TEXT.to_string(),
            origin: Rect::new(100.0, 100.0, 300.0, 400.0),
            state: Arc::new(Mutex::new(GridState {
                window: Some(Rect::new(90.0, 60.0, 400.0, 500.0)),
                ..Default::default()
            })),
        }
    }

    fn set(&self, change: impl FnOnce(&mut GridState)) {
        change(&mut self.state.lock().unwrap());
    }
}

impl TextSurface<Stage> for Grid {
    fn bounds(&self, range: Range<u32>) -> Result<Rect<Stage>, SurfaceError> {
        let mut s = self.state.lock().unwrap();
        s.bounds_asked += 1;
        if s.gone {
            return Err(SurfaceError::Gone);
        }
        if s.empty_rects {
            return Ok(Rect::new(self.origin.x, self.origin.y, 0.0, 0.0));
        }
        let (line, col) = (range.start / PER_LINE, range.start % PER_LINE);
        let end_line = (range.end - 1) / PER_LINE;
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

    fn bounds_context(&self) -> Bounds<Stage> {
        Bounds {
            element: Some(self.origin),
            visible: Some(self.origin),
            screens: vec![Rect::new(0.0, 0.0, 1440.0, 900.0)],
            scale: self.state.lock().unwrap().scale,
        }
    }

    fn window(&self) -> WindowState<Stage> {
        let s = self.state.lock().unwrap();
        WindowState {
            frame: s.window,
            onscreen: !s.offscreen,
            occluders: s.occluders.clone(),
        }
    }

    fn window_ref(&self) -> WindowRef {
        WindowRef::new("the source window")
    }

    fn warming(&self) -> bool {
        self.state.lock().unwrap().warming
    }

    fn looks(&self) -> bool {
        self.state.lock().unwrap().looks
    }

    fn in_sight(&self, words: &[Range<u32>]) -> Option<Vec<Rect<Stage>>> {
        if self.state.lock().unwrap().unseen {
            return None;
        }
        words
            .iter()
            .map(|it| self.bounds(it.clone()).ok())
            .collect()
    }

    fn rest(&self) -> bool {
        let mut s = self.state.lock().unwrap();
        if s.looks {
            s.rests.push(true);
        }
        s.looks
    }

    fn wake(&self) {
        self.state.lock().unwrap().rests.push(false);
    }
}

/// How the selection of the fake was read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Read {
    Anchored,
    Copy,
}

struct Recorder {
    /// What was drawn, `None` for each time the panel was hidden.
    shown: Vec<Option<Drawing<Stage>>>,
    active: Vec<bool>,
    read: Read,
    look: Look,
    grid: Grid,
    opened: u32,
}

impl Recorder {
    fn new() -> Self {
        Self {
            shown: Vec::new(),
            active: Vec::new(),
            read: Read::Anchored,
            look: LOOK,
            grid: Grid::new(),
            opened: 0,
        }
    }
}

const LOOK: Look = Look {
    enabled: true,
    style: HighlightStyle::Marker,
    color: HighlightColor::Blue,
    appearance: Appearance::Light,
};

impl Platform for Recorder {
    type Space = Stage;

    fn open(&mut self, segment: &ReadingSegment) -> Source<Stage> {
        self.opened += 1;
        match self.read {
            Read::Copy => Source::Copy,
            Read::Anchored => Source::Anchored {
                raw: UserText::new(segment.display_text.clone()),
                surface: Box::new(self.grid.clone()),
            },
        }
    }

    fn look(&self) -> Look {
        self.look
    }

    fn draw(&mut self, drawing: Drawing<Stage>) {
        self.shown.push(Some(drawing));
    }

    fn hide(&mut self) {
        self.shown.push(None);
    }

    fn in_place_changed(&mut self, _read_id: u64, active: bool) {
        self.active.push(active);
    }
}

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

fn ended() -> ReadingEnded {
    ReadingEnded {
        read_id: 7,
        reason: ReadingEndReason::Finished,
    }
}

/// A read that began, with its first chunk.
struct Setup {
    c: Controller<Recorder>,
    grid: Grid,
    t0: Instant,
}

impl Setup {
    fn new() -> Self {
        Self::with(Recorder::new(), true, None)
    }

    fn over(grid: Grid) -> Self {
        let recorder = Recorder {
            grid,
            ..Recorder::new()
        };
        Self::with(recorder, true, None)
    }

    fn with(recorder: Recorder, word_highlight: bool, fallback: Option<FallbackReason>) -> Self {
        let grid = recorder.grid.clone();
        let mut c = Controller::new(recorder);
        let t0 = Instant::now();
        c.on_segment(&segment(word_highlight));
        c.on_chunk(chunk(fallback));
        Self { c, grid, t0 }
    }

    /// Plays at `played` (paused, so the clock does not run) and ticks. What
    /// the panel shows after it, `None` when it is hidden.
    fn at(&mut self, played: u64, after: Duration) -> Option<Drawing<Stage>> {
        let now = self.t0 + after;
        let progress = ReadingProgress {
            read_id: 7,
            played,
            sample_rate: 1000,
            state: PlaybackState::Paused,
            latency_samples: 0,
        };
        self.c.on_progress(&progress, now);
        self.c.tick(now);
        self.c.platform.shown.last().cloned().flatten()
    }

    fn active(&self) -> &[bool] {
        &self.c.platform.active
    }
}

/// The word drawn, with its mark and its text.
fn word(drawing: Option<Drawing<Stage>>) -> (Rect<Stage>, WordMark, Option<WordText>) {
    match drawing.map(|d| d.highlight) {
        Some(Highlight::Word { rect, mark, text }) => (rect, mark, text),
        other => panic!("not a word: {other:?}"),
    }
}

fn text(drawing: Option<Drawing<Stage>>) -> Option<String> {
    word(drawing).2.map(|t| t.text.into_exposed())
}

/// The lines of the sentence drawn.
fn lines(drawing: Option<Drawing<Stage>>) -> Vec<Rect<Stage>> {
    match drawing.map(|d| d.highlight) {
        Some(Highlight::Sentence { lines, .. }) => lines,
        other => panic!("not a sentence: {other:?}"),
    }
}

const fn ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}
