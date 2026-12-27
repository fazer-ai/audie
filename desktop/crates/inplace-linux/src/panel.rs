//! What is drawn, on one X11 window that lies over the whole source window and is clear everywhere
//! but at the word.
//!
//! A window moved to each word tears: its new place and its new content reach the screen by
//! different ways, and for a frame one of them is old. This one stays where it is and only its
//! content changes, the word before wiped and the next one drawn in a single copy.

use std::cell::Cell;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use audie_inplace::color::Rgba;
use audie_inplace::gnome::Display;
use audie_inplace::palette::Appearance;
use audie_inplace::space::{Rect, Stage};
use audie_inplace::{Panel, PanelFrame, Upkeep};

use crate::picture::{Area, Grid, Picture, draw};

/// The source window, as the panel needs to know it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Source {
    pub(crate) frame: Rect<Stage>,
    pub(crate) display: Display,
}

/// The colors of the system.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Theme {
    pub(crate) appearance: Appearance,
    /// What selected text is painted in.
    pub(crate) selection: Rgba,
}

impl Default for Theme {
    /// The one Ubuntu comes with.
    fn default() -> Self {
        Self {
            appearance: Appearance::Light,
            selection: Rgba::hex(0xe95420),
        }
    }
}

/// The window, as the X server has to provide it. No call waits for an answer.
pub(crate) trait Canvas: Send + 'static {
    /// Opens the window over `area` of the screen, with nothing on it. Closes the one before.
    fn open(&mut self, area: Area);
    /// Replaces a `region` of the window, all at once: by `picture`, which may cover less of it,
    /// and by nothing around that.
    fn paint(&mut self, region: Area, picture: Option<&Picture>);
    fn close(&mut self);
}

/// Draws on a canvas, and knows what is on it.
struct Painter<C> {
    canvas: C,
    /// Where the window is on the screen.
    open: Option<Area>,
    /// What of it is drawn on.
    drawn: Option<Area>,
}

impl<C: Canvas> Painter<C> {
    fn show(&mut self, frame: &PanelFrame<Stage>, source: &Source, selection: Rgba) {
        let over = over(source);
        if self.open != Some(over) {
            self.canvas.open(over);
            self.open = Some(over);
            self.drawn = None;
        }
        let grid = Grid {
            ratio: source.display.x11_ratio,
            origin: (over.x, over.y),
        };
        let picture = draw(&frame.layout, grid, selection);
        self.replace(Some(&picture));
    }

    fn hide(&mut self) {
        self.replace(None);
    }

    fn replace(&mut self, picture: Option<&Picture>) {
        let next = picture.map(|p| p.area);
        let region = match (self.drawn, next) {
            (Some(old), Some(new)) => Some(old.union(new)),
            (old, new) => old.or(new),
        };
        let inside = self.open.map(|open| Area { x: 0, y: 0, ..open });
        if let Some(region) = region.zip(inside).and_then(|(r, i)| r.intersection(i)) {
            self.canvas.paint(region, picture);
        }
        self.drawn = next;
    }

    fn close(&mut self) {
        if self.open.take().is_some() {
            self.canvas.close();
        }
        self.drawn = None;
    }
}

/// The part of the screen the canvas takes: the source window, and one column more. GNOME takes an
/// override-redirect window of exactly the size of a monitor for a full screen app, and hides its
/// bar for it.
fn over(source: &Source) -> Area {
    let r = source.display.to_x11(source.frame);
    let (left, top) = (r.x.floor() as i32 - 1, r.y.floor() as i32);
    Area {
        x: left,
        y: top,
        w: r.max_x().ceil() as i32 - left,
        h: r.max_y().ceil() as i32 - top,
    }
}

/// The panel and what puts it away. The window is kept through the pauses of a reading, and closed
/// when it ends: a clear window over an app is still one more for GNOME to compose.
pub(crate) fn panel<C: Canvas>(
    canvas: C,
    theme: impl Fn() -> Theme + Send + 'static,
) -> (impl Panel<Stage> + 'static, impl Upkeep + 'static) {
    let painter = Arc::new(Mutex::new(Painter {
        canvas,
        open: None,
        drawn: None,
    }));
    let panel = WordPanel {
        painter: Arc::clone(&painter),
        read_theme: theme,
        theme: Cell::default(),
    };
    (panel, Closer(painter))
}

struct WordPanel<C, T> {
    painter: Arc<Mutex<Painter<C>>>,
    read_theme: T,
    /// As it was at the last segment: reading it asks another program.
    theme: Cell<Theme>,
}

impl<C: Canvas, T: Fn() -> Theme + Send> Panel<Stage> for WordPanel<C, T> {
    fn show(&mut self, frame: &PanelFrame<Stage>) {
        if let Some(source) = frame.window.get::<Source>() {
            lock(&self.painter).show(frame, source, self.theme.get().selection);
        }
    }

    fn hide(&mut self) {
        lock(&self.painter).hide();
    }

    fn appearance(&self) -> Appearance {
        self.theme.set((self.read_theme)());
        self.theme.get().appearance
    }
}

struct Closer<C>(Arc<Mutex<Painter<C>>>);

impl<C: Canvas> Upkeep for Closer<C> {
    fn reading_ended(&mut self) {
        lock(&self.0).close();
    }

    fn stop(&mut self) {
        lock(&self.0).close();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
