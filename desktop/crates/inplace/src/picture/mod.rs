//! A text that was read from a picture of the screen.
//!
//! No app says where its words are, but the picture does, for as long as the same is on the screen.
//! So the screen is looked at again and again while the text is read, and a word has a place only
//! when what is there now is what was there in the picture.

mod find;
#[cfg(test)]
mod tests;

use std::ops::Range;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use audie_platform::picture::{Picture, Word};

pub use find::Pixels;

use find::Found;

use crate::plausible::Bounds;
use crate::space::{Rect, Scale, Space};
use crate::surface::{SurfaceError, TextSurface, WindowRef, WindowState};

/// Between two looks at the screen. What changes under the highlight is noticed this late, unless the
/// window moved or something was scrolled, which are known at once.
const NEXT_LOOK: Duration = Duration::from_millis(80);

/// What was seen this long ago says nothing anymore.
const OLD: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Display<S: Space> {
    pub frame: Rect<S>,
    /// How many pixels are in a unit of the space.
    pub pixels: f64,
    pub scale: Scale,
}

/// The screen, for what was read from a picture of it.
pub trait Screens<S: Space>: Send + Sync + 'static {
    fn displays(&self) -> Vec<Display<S>>;

    /// What is on `area` of a display now, in its pixels. `None` when the system does not give it.
    fn pixels(&self, display: &Display<S>, area: Rect<S>) -> Option<Pixels>;

    /// The same, for an area that is asked for again and again.
    fn watched(&self, display: &Display<S>, area: Rect<S>) -> Option<Pixels> {
        self.pixels(display, area)
    }

    /// Nothing is asked for a while: lets go of what [`watched`](Self::watched) keeps.
    fn rest(&self) {}

    /// The window in front of all the others that are on `area`.
    fn window_on(&self, area: &Rect<S>) -> Option<WindowRef>;

    fn window_state(&self, window: &WindowRef) -> WindowState<S>;

    /// A number that changes when something is scrolled, on a system that tells.
    fn scrolls(&self) -> u32 {
        0
    }

    /// Whether the pixels have what is under the mark, and not the mark.
    fn sees_under_the_mark(&self) -> bool {
        false
    }
}

/// Finds `picture` on the screen, where `text` was read from it. `None` when it is not there, or when
/// it is there twice.
pub fn locate<S: Space>(
    screens: &Arc<impl Screens<S>>,
    text: &str,
    picture: &Arc<Picture>,
) -> Option<Box<dyn TextSurface<S>>> {
    let (tell, told) = mpsc::channel();
    let text = PictureText::find(screens, text, picture, tell)?;
    let watch = Arc::clone(&text.watch);
    let spawned = thread::Builder::new()
        .name("picture-watch".into())
        .spawn(move || {
            let mut is_resting = false;
            loop {
                let order = if is_resting {
                    told.recv().map_err(RecvTimeoutError::from)
                } else {
                    told.recv_timeout(NEXT_LOOK)
                };
                match order {
                    Ok(Order::Rest) => {
                        is_resting = true;
                        watch.screens.rest();
                        tracing::info!(
                            "in-place highlight: a long pause, nobody looks at the screen"
                        );
                    }
                    Ok(Order::Look) => {
                        is_resting = false;
                        tracing::info!("in-place highlight: the screen is looked at again");
                        watch.look();
                    }
                    Err(RecvTimeoutError::Timeout) => watch.look(),
                    // Only the text has the other end, so nothing is looked at after the reading, nor kept.
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        });
    if let Err(error) = spawned {
        tracing::warn!(%error, "in-place highlight: nothing looks at the screen");
        return None;
    }
    Some(Box::new(text))
}

/// For the thread that looks at the screen. Only it does, so nothing is looked at after a rest.
enum Order {
    Rest,
    Look,
}

/// What the last look at the screen found.
struct Seen<S: Space> {
    at: Instant,
    scrolls: u32,
    window: WindowRef,
    frame: Option<Rect<S>>,
    /// For each word of the picture, whether it still is there.
    words: Vec<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Trust {
    Yes,
    /// It was said to be gone while this app was over it.
    Asked,
    /// And there it was. It would have the mark again, be said to be gone, and so on.
    No,
}

impl Trust {
    /// Whether the word is there, after one more look.
    fn take(&mut self, found: Found) -> bool {
        *self = match (*self, found) {
            (Self::No, _) | (Self::Asked, Found::Seen(true)) => Self::No,
            (_, Found::Hidden(false)) => Self::Asked,
            _ => Self::Yes,
        };
        *self == Self::Yes && found.is_there()
    }
}

struct Watch<S: Space, G> {
    screens: Arc<G>,
    picture: Arc<Picture>,
    display: Display<S>,
    /// Where the picture is, in pixels of the display.
    at: (usize, usize),
    seen: Mutex<Option<Seen<S>>>,
    /// What was seen before this is from before a rest.
    since: Mutex<Instant>,
    /// What the looks so far say of each word, to trust one that is under the mark.
    trust: Mutex<Vec<Trust>>,
}

impl<S: Space, G: Screens<S>> Watch<S, G> {
    /// A rectangle of the picture on the screen.
    fn place(&self, left: f64, top: f64, width: f64, height: f64) -> Rect<S> {
        let Display { frame, pixels, .. } = self.display;
        Rect::new(
            frame.x + (self.at.0 as f64 + left) / pixels,
            frame.y + (self.at.1 as f64 + top) / pixels,
            width / pixels,
            height / pixels,
        )
    }

    fn area(&self) -> Rect<S> {
        let Picture { width, height, .. } = *self.picture;
        self.place(0.0, 0.0, width as f64, height as f64)
    }

    fn look(&self) {
        let seen = self.see();
        *self.seen.lock().unwrap_or_else(PoisonError::into_inner) = seen;
    }

    fn see(&self) -> Option<Seen<S>> {
        // Before the pixels: a change in the meantime makes what was seen old.
        let at = Instant::now();
        let scrolls = self.screens.scrolls();
        let area = self.area();
        let window = self.screens.window_on(&area)?;
        let frame = self.screens.window_state(&window).frame;
        // In whole units, which is what a system takes.
        let Display {
            frame: of, pixels, ..
        } = self.display;
        let (left, top) = ((area.x - of.x).floor(), (area.y - of.y).floor());
        let whole = Rect::new(
            of.x + left,
            of.y + top,
            (area.max_x() - of.x).ceil() - left,
            (area.max_y() - of.y).ceil() - top,
        );
        let screen = self.screens.watched(&self.display, whole)?;
        let inside = |at: usize, start: f64| at.checked_sub((start * pixels).round() as usize);
        let corner = (inside(self.at.0, left)?, inside(self.at.1, top)?);
        let find = find::words_on(&self.picture, &screen, corner);
        let mut trust = self.trust.lock().unwrap_or_else(PoisonError::into_inner);
        let words = self.picture.words.iter().zip(trust.iter_mut());
        let words = words.map(|(word, trust)| trust.take(find(word)));
        Some(Seen {
            at,
            scrolls,
            window,
            frame,
            words: words.collect(),
        })
    }

    /// Calls `with` with what was seen, when it still says something.
    fn fresh<T>(&self, with: impl FnOnce(&Seen<S>) -> Option<T>) -> Option<T> {
        let seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        let seen = seen.as_ref()?;
        let is_fresh = seen.at.elapsed() < OLD
            && seen.at >= *self.since.lock().unwrap_or_else(PoisonError::into_inner)
            && seen.scrolls == self.screens.scrolls()
            && seen.frame == self.screens.window_state(&seen.window).frame;
        is_fresh.then(|| with(seen))?
    }
}

/// The text of a picture, over what it was taken from.
struct PictureText<S: Space, G> {
    text: Vec<u16>,
    watch: Arc<Watch<S, G>>,
    orders: Sender<Order>,
    /// The last one that was there.
    window: Mutex<WindowRef>,
}

impl<S: Space, G: Screens<S>> PictureText<S, G> {
    fn find(
        screens: &Arc<G>,
        text: &str,
        picture: &Arc<Picture>,
        orders: Sender<Order>,
    ) -> Option<Self> {
        // The mark may be over this one and the one before it. Something else has to be in sight.
        if picture.words.len() < 3 && !screens.sees_under_the_mark() {
            return None;
        }
        let mut places = screens.displays().into_iter().flat_map(|display| {
            let screen = screens.pixels(&display, display.frame);
            let places = screen.map(|screen| find::places(picture, &screen));
            let places = places.unwrap_or_default().into_iter();
            places.map(move |at| (display, at))
        });
        let (display, at) = places.next()?;
        if places.next().is_some() {
            tracing::info!("in-place highlight: the picture is twice on the screen");
            return None;
        }
        let watch = Watch {
            screens: Arc::clone(screens),
            picture: Arc::clone(picture),
            display,
            at,
            seen: Mutex::default(),
            since: Mutex::new(Instant::now()),
            trust: Mutex::new(vec![Trust::Yes; picture.words.len()]),
        };
        watch.look();
        let window = watch.fresh(|seen| Some(seen.window.clone()))?;
        Some(Self {
            text: text.encode_utf16().collect(),
            watch: Arc::new(watch),
            orders,
            window: Mutex::new(window),
        })
    }

    /// The words of the picture in a range of the text, when they are all of what is said in it and
    /// in one line.
    fn words(&self, range: &Range<usize>) -> Option<Range<usize>> {
        let words = &self.watch.picture.words;
        let start = words.partition_point(|word| word.range.end <= range.start);
        let end = words.partition_point(|word| word.range.start < range.end);
        let found = words.get(start..end)?;
        let first = found.first()?;
        let middle = |word: &Word| word.top + word.height / 2.0;
        let in_line = |word: &Word| (first.top..first.top + first.height).contains(&middle(word));
        let mut at = range.start;
        for word in found {
            if !in_line(word) || self.says_something(at..word.range.start) {
                return None;
            }
            at = word.range.end;
        }
        (!self.says_something(at..range.end)).then_some(start..end)
    }

    /// Around some words of the picture, when all of them are there.
    fn place(&self, seen: &Seen<S>, words: Range<usize>) -> Option<Rect<S>> {
        if !seen.words.get(words.clone())?.iter().all(|there| *there) {
            return None;
        }
        let words = self.watch.picture.words.get(words)?.iter();
        let places = words.map(|word| {
            self.watch
                .place(word.left, word.top, word.width, word.height)
        });
        places.reduce(|all, word| all.union(&word))
    }

    fn says_something(&self, range: Range<usize>) -> bool {
        let units = self.text.get(range).unwrap_or_default();
        char::decode_utf16(units.iter().copied()).any(|c| c.is_ok_and(char::is_alphanumeric))
    }
}

impl<S: Space, G: Screens<S>> TextSurface<S> for PictureText<S, G> {
    fn bounds(&self, range: Range<u32>) -> Result<Rect<S>, SurfaceError> {
        let range = range.start as usize..range.end as usize;
        let words = self.words(&range).ok_or(SurfaceError::Failed)?;
        let place = self.watch.fresh(|seen| self.place(seen, words));
        place.ok_or(SurfaceError::Failed)
    }

    fn looks(&self) -> bool {
        true
    }

    fn in_sight(&self, words: &[Range<u32>]) -> Option<Vec<Rect<S>>> {
        let words = words
            .iter()
            .filter_map(|it| self.words(&(it.start as usize..it.end as usize)));
        // One look at all of them: asking whether it is still good costs more than the words do.
        self.watch
            .fresh(|seen| words.map(|it| self.place(seen, it)).collect())
    }

    fn string(&self, range: Range<u32>) -> Result<String, SurfaceError> {
        let units = self.text.get(range.start as usize..range.end as usize);
        units
            .and_then(|units| String::from_utf16(units).ok())
            .ok_or(SurfaceError::Failed)
    }

    fn bounds_context(&self) -> Bounds<S> {
        let displays = self.watch.screens.displays();
        Bounds {
            element: Some(self.watch.area()),
            visible: None,
            screens: displays.iter().map(|display| display.frame).collect(),
            scale: self.watch.display.scale,
        }
    }

    fn window(&self) -> WindowState<S> {
        self.watch.screens.window_state(&self.window_ref())
    }

    fn window_ref(&self) -> WindowRef {
        let mut window = self.window.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(seen) = self.watch.fresh(|seen| Some(seen.window.clone())) {
            *window = seen;
        }
        window.clone()
    }

    /// The first word may have no place, or something may be over it.
    fn warming(&self) -> bool {
        true
    }

    fn rest(&self) -> bool {
        // Nobody listens when the thread is gone, and then nobody looks.
        drop(self.orders.send(Order::Rest));
        true
    }

    fn wake(&self) {
        let mut since = (self.watch.since.lock()).unwrap_or_else(PoisonError::into_inner);
        *since = Instant::now();
        drop(self.orders.send(Order::Look));
    }
}
