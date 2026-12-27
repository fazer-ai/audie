//! A desktop with one text on it.

use std::ops::Range;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use audie_inplace::space::{Physical, Rect, Scale};
use audie_inplace::{SurfaceError, WindowState};
use unicode_segmentation::UnicodeSegmentation;

use crate::face::Face;
use crate::host::{Answer, Desktop, Element, End, Passage, PassageFont, TextColors, Window};

pub const APP: u32 = 7;
pub const WINDOW: Window = Window(70);
/// How wide a UTF-16 unit is drawn and how tall a line is.
pub const LETTER: f64 = 10.0;
pub const LINE: f64 = 20.0;

/// What an app counts as one character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    /// Chromium, WPF.
    Grapheme,
    /// Notepad.
    Utf16,
}

pub struct World {
    pub start: Instant,
    pub elapsed: Duration,
    /// How long each question to the app takes.
    pub cost: Duration,
    pub questions: usize,
    pub text: String,
    pub unit: Unit,
    /// In UTF-16.
    pub selected: Range<usize>,
    /// When the app starts having its text, and its rectangles.
    pub text_at: Duration,
    pub rects_at: Duration,
    /// Until when the app does not answer about its selection.
    pub silent_until: Duration,
    /// How far down the text was scrolled, in pixels.
    pub scrolled: f64,
    /// The space above the text, which the rectangles of the first line cover too.
    pub margin: f64,
    /// The rectangles of what does not show are one pixel wide instead of missing.
    pub one_pixel: bool,
    /// What every question to the app fails with.
    pub fail: Option<SurfaceError>,
    /// How many elements are between the focused one and the one with the text.
    pub depth: usize,
    /// The app does not know that something is selected.
    pub unaware: bool,
    pub process: u32,
    pub front: Option<(Window, u32)>,
    pub framework: &'static str,
    pub class: &'static str,
    pub onscreen: bool,
    pub scale: f64,
    pub font: Option<PassageFont>,
    pub colors: Option<TextColors>,
    pub dark_window: Option<bool>,
    pub dark_system: bool,
}

#[derive(Clone)]
pub struct Fake(Arc<Mutex<World>>);

impl Fake {
    /// The whole of `text` is selected.
    pub fn new(text: &str) -> Self {
        Self(Arc::new(Mutex::new(World {
            start: Instant::now(),
            elapsed: Duration::ZERO,
            cost: Duration::ZERO,
            questions: 0,
            selected: 0..text.encode_utf16().count(),
            text: text.to_owned(),
            unit: Unit::Grapheme,
            text_at: Duration::ZERO,
            rects_at: Duration::ZERO,
            silent_until: Duration::ZERO,
            scrolled: 0.0,
            margin: 0.0,
            one_pixel: false,
            fail: None,
            depth: 0,
            unaware: false,
            process: APP,
            front: Some((WINDOW, APP)),
            framework: "WPF",
            class: "TextBox",
            onscreen: true,
            scale: 1.0,
            font: None,
            colors: None,
            dark_window: None,
            dark_system: false,
        })))
    }

    pub fn world(&self) -> MutexGuard<'_, World> {
        self.0.lock().unwrap()
    }

    pub fn wait(&self, time: Duration) {
        self.world().elapsed += time;
    }

    /// The passage of the selection.
    pub fn selection(&self) -> FakePassage {
        let selected = self.world().selected.clone();
        FakePassage {
            fake: self.clone(),
            range: Mutex::new(selected),
        }
    }

    pub fn element(&self) -> FakeElement {
        FakeElement {
            fake: self.clone(),
            above_focus: 0,
        }
    }

    fn ask(&self) -> Answer<MutexGuard<'_, World>> {
        let mut world = self.world();
        world.questions += 1;
        let cost = world.cost;
        world.elapsed += cost;
        world.fail.map_or(Ok(world), Err)
    }
}

pub struct FakeElement {
    fake: Fake,
    above_focus: usize,
}

impl Element for FakeElement {
    type Passage = FakePassage;

    fn process(&self) -> Answer<u32> {
        Ok(self.fake.ask()?.process)
    }

    fn parent(&self) -> Answer<Option<Self>> {
        let above_focus = self.above_focus + 1;
        Ok((above_focus < 20).then(|| Self {
            fake: self.fake.clone(),
            above_focus,
        }))
    }

    fn selections(&self) -> Answer<Vec<FakePassage>> {
        let world = self.fake.ask()?;
        if world.elapsed < world.silent_until {
            return Err(SurfaceError::Failed);
        }
        let there =
            world.elapsed >= world.text_at && self.above_focus == world.depth && !world.unaware;
        drop(world);
        Ok(if there {
            vec![self.fake.selection()]
        } else {
            Vec::new()
        })
    }

    fn whole(&self) -> Answer<Option<FakePassage>> {
        let world = self.fake.ask()?;
        let there = world.elapsed >= world.text_at && self.above_focus == world.depth;
        let length = world.text.encode_utf16().count();
        drop(world);
        Ok(there.then(|| FakePassage {
            fake: self.fake.clone(),
            range: Mutex::new(0..length),
        }))
    }

    fn frame(&self) -> Option<Rect<Physical>> {
        Some(Rect::new(100.0, 100.0, 2000.0, 300.0))
    }

    fn framework(&self) -> String {
        self.fake.world().framework.to_owned()
    }

    fn class(&self) -> String {
        self.fake.world().class.to_owned()
    }
}

pub struct FakePassage {
    fake: Fake,
    /// In UTF-16.
    range: Mutex<Range<usize>>,
}

impl FakePassage {
    fn range(&self) -> Range<usize> {
        self.range.lock().unwrap().clone()
    }

    fn put(&self, end: End, at: usize) {
        let mut range = self.range.lock().unwrap();
        *range = match end {
            End::First => at..range.end.max(at),
            End::Last => range.start.min(at)..at,
        };
    }
}

impl World {
    /// Every place a passage of this app can stop at, in UTF-16.
    fn stops(&self) -> Vec<usize> {
        let length = self.text.encode_utf16().count();
        match self.unit {
            Unit::Utf16 => (0..=length).collect(),
            Unit::Grapheme => std::iter::once(0)
                .chain(self.text.graphemes(true).scan(0, |at, g| {
                    *at += g.encode_utf16().count();
                    Some(*at)
                }))
                .collect(),
        }
    }

    fn slice(&self, range: Range<usize>) -> String {
        let units: Vec<u16> = self.text.encode_utf16().collect();
        String::from_utf16_lossy(&units[range])
    }
}

impl Passage for FakePassage {
    fn copy(&self) -> Answer<Self> {
        drop(self.fake.ask()?);
        Ok(Self {
            fake: self.fake.clone(),
            range: Mutex::new(self.range()),
        })
    }

    fn text(&self) -> Answer<String> {
        Ok(self.fake.ask()?.slice(self.range()))
    }

    fn rects(&self) -> Answer<Vec<Rect<Physical>>> {
        let world = self.fake.ask()?;
        if world.elapsed < world.rects_at {
            return Ok(Vec::new());
        }
        let range = self.range();
        let before = world.slice(0..range.start);
        let first_line = before.matches('\n').count();
        let mut column = before
            .rsplit('\n')
            .next()
            .unwrap_or_default()
            .encode_utf16()
            .count();
        let mut rects = Vec::new();
        for (line, part) in (first_line..).zip(world.slice(range).split('\n')) {
            let width = part.encode_utf16().count();
            let above = if line == 0 { world.margin } else { 0.0 };
            let y = 100.0 + world.margin - above + line as f64 * LINE - world.scrolled;
            if y < 100.0 && world.one_pixel {
                rects.push(Rect::new(100.0, 100.0, 1.0, 1.0));
            } else if y >= 100.0 && width > 0 {
                let x = 100.0 + column as f64 * LETTER;
                rects.push(Rect::new(x, y, width as f64 * LETTER, LINE + above));
            }
            column = 0;
        }
        Ok(rects)
    }

    fn step(&self, end: End, by: i32) -> Answer<i32> {
        let stops = self.fake.ask()?.stops();
        let range = self.range();
        let at = match end {
            End::First => range.start,
            End::Last => range.end,
        };
        let from = stops.partition_point(|stop| *stop < at);
        let to = from.saturating_add_signed(by as isize).min(stops.len() - 1);
        self.put(end, stops[to]);
        Ok(to as i32 - from as i32)
    }

    fn meet(&self, end: End, other: &Self, to: End) -> Answer<()> {
        drop(self.fake.ask()?);
        let other = other.range();
        self.put(
            end,
            match to {
                End::First => other.start,
                End::Last => other.end,
            },
        );
        Ok(())
    }

    fn font(&self) -> Option<PassageFont> {
        self.fake.ask().ok()?.font.clone()
    }

    fn colors(&self) -> Option<TextColors> {
        self.fake.ask().ok()?.colors
    }
}

impl Desktop for Fake {
    type Element = FakeElement;

    fn focused(&self) -> Answer<FakeElement> {
        drop(self.ask()?);
        Ok(self.element())
    }

    fn foreground(&self) -> Option<(Window, u32)> {
        self.world().front
    }

    fn window(&self, window: Window) -> WindowState<Physical> {
        assert_eq!(window, WINDOW);
        WindowState {
            frame: Some(Rect::new(90.0, 50.0, 1000.0, 400.0)),
            onscreen: self.world().onscreen,
            occluders: Vec::new(),
        }
    }

    fn displays(&self) -> Vec<Rect<Physical>> {
        vec![Rect::new(0.0, 0.0, 3840.0, 2160.0)]
    }

    fn scale(&self, _: Window) -> Scale {
        Scale::new(self.world().scale)
    }

    fn line_height(&self, _: &Face, size: f64) -> Option<f64> {
        Some(size * 1.5)
    }

    fn dark_window(&self, _: Window) -> Option<bool> {
        self.world().dark_window
    }

    fn dark_system(&self) -> bool {
        self.world().dark_system
    }

    fn now(&self) -> Instant {
        let world = self.world();
        world.start + world.elapsed
    }

    fn sleep(&self, time: Duration) {
        self.wait(time);
    }
}
