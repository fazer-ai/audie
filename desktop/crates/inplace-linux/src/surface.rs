//! The text of an app, to the highlight: asked at every tick, from the highlight's own thread.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::time::{Duration, Instant};

use audie_inplace::gnome::{Reading, Toolkit, Windowing};
use audie_inplace::space::{AtSpi, Rect, Scale, Stage};
use audie_inplace::{Bounds, SurfaceError, TextSurface, WindowRef, WindowState};
use audie_user_text::UserText;

use crate::host::{Answer, Host, Node, Silence};
use crate::letters::{Run, is_artifact};
use crate::locate::{Anchor, FIRST_LOOK, Lookup, NEXT_LOOK, locate};
use crate::monitors::{Monitors, points};
use crate::panel::Source;

/// How long an app may take to say where its words are.
const WARM_UP: Duration = Duration::from_secs(10);
/// An app that let a call time out is not asked again for this long: the highlight would stand
/// still, and so would everything else its thread does. Short enough that one slow answer hides the
/// marker without giving the page up, which takes a second.
const PATIENCE: Duration = Duration::from_millis(500);
/// How far up from the text what cuts it is looked for.
const HIGHEST: usize = 32;

/// What is asked for when the text was not found yet.
struct Wanted {
    text: UserText,
    process: Option<u32>,
    windowing: Windowing,
}

/// Where the source window was when it was last asked.
#[derive(Clone, Copy)]
struct Seen {
    source: Source,
    /// The size the app gives its window, and the one the Shell gave it then.
    app: (f64, f64),
}

pub(crate) struct AppText<H> {
    host: H,
    wanted: Wanted,
    /// Set once, later than the start by an app that was busy or not ready.
    anchor: RefCell<Option<Box<Anchor>>>,
    monitors: RefCell<Option<Monitors>>,
    seen: Cell<Option<Seen>>,
    warm_until: Instant,
    /// It gave the place of a word already.
    answered: Cell<bool>,
    slow_until: Cell<Option<Instant>>,
}

impl<H: Host> AppText<H> {
    /// `None` when nothing in the app the user is in can be that text.
    pub(crate) fn find(host: H, process: Option<u32>, text: &str) -> Option<Self> {
        let windowing = match host.x11_focused()? {
            true => Windowing::X11,
            false => Windowing::Wayland,
        };
        let anchor = match locate(&host, process, windowing, text, FIRST_LOOK) {
            Lookup::Found(anchor) => Some(anchor),
            Lookup::NotYet => None,
            Lookup::NotHere => return None,
        };
        let wanted = Wanted {
            text: UserText::new(text),
            process,
            windowing,
        };
        Some(Self {
            warm_until: host.now() + WARM_UP,
            host,
            wanted,
            anchor: RefCell::new(anchor),
            monitors: RefCell::new(None),
            seen: Cell::new(None),
            answered: Cell::new(false),
            slow_until: Cell::new(None),
        })
    }

    /// Asks the app, unless it was too slow a moment ago.
    fn ask<T>(&self, question: impl FnOnce(&H) -> Answer<T>) -> Answer<T> {
        let now = self.host.now();
        if self.slow_until.get().is_some_and(|until| now < until) {
            return Err(Silence::TimedOut);
        }
        let answer = question(&self.host);
        if matches!(answer, Err(Silence::TimedOut)) {
            self.slow_until.set(Some(self.host.now() + PATIENCE));
        }
        answer
    }

    /// Looks for the text again, in an app that was not ready.
    fn look_again(&self) {
        if self.anchor.borrow().is_none() && self.warming() {
            let Wanted {
                text,
                process,
                windowing,
            } = &self.wanted;
            if let Lookup::Found(anchor) =
                locate(&self.host, *process, *windowing, text.expose(), NEXT_LOOK)
            {
                self.anchor.replace(Some(anchor));
            }
        }
    }

    fn with_anchor<T>(&self, use_it: impl FnOnce(&Anchor) -> Answer<T>) -> Answer<T> {
        self.anchor
            .borrow()
            .as_deref()
            .ok_or(Silence::Refused)
            .and_then(use_it)
    }

    /// The size the app gives its window. Asked again when the Shell's changes.
    fn app_size(&self, anchor: &Anchor, frame: &Rect<Stage>) -> Answer<(f64, f64)> {
        if let Some(seen) = self.seen.get()
            && (seen.source.frame.w, seen.source.frame.h) == (frame.w, frame.h)
        {
            return Ok(seen.app);
        }
        let size = self.ask(|host| host.extents(&anchor.frame, anchor.reading.ask()))?;
        Ok((size.w, size.h))
    }

    /// Finds the window, and remembers it for the words that are asked next.
    fn look_at_window(&self, anchor: &Anchor) -> Answer<Option<WindowState<Stage>>> {
        let Some(placed) = anchor.windows.place(&self.host, &anchor.window)? else {
            return Ok(None);
        };
        if self.monitors.borrow().is_none() {
            self.monitors.replace(self.host.monitors());
        }
        let width = self.host.x11_width();
        let display = self
            .monitors
            .borrow()
            .as_ref()
            .and_then(|m| m.display_of(&placed.frame, width))
            .ok_or(Silence::Refused)?;
        let app = self.app_size(anchor, &placed.frame)?;
        self.seen.set(Some(Seen {
            source: Source {
                frame: placed.frame,
                display,
            },
            app,
        }));
        Ok(Some(WindowState {
            frame: Some(placed.frame),
            onscreen: true,
            occluders: placed.above,
        }))
    }

    fn to_stage(&self, reading: Reading, answer: Rect<AtSpi>) -> Answer<Rect<Stage>> {
        let Seen { source, app } = self.seen.get().ok_or(Silence::Refused)?;
        Ok(reading.to_stage(answer, app, &source.frame, &source.display))
    }

    fn run_extents(&self, anchor: &Anchor, run: &Run) -> Answer<Rect<AtSpi>> {
        let from = anchor.reading.ask();
        let ask = |range: Range<i32>| self.ask(|host| host.range_extents(&run.node, range, from));
        match anchor.toolkit {
            // On GTK 4 a range answers with its first character only.
            Toolkit::Gtk if run.range.len() > 1 => {
                let first = ask(run.range.start..run.range.start + 1)?;
                let last = ask(run.range.end - 1..run.range.end)?;
                Ok(first.union(&last))
            }
            _ => ask(run.range.clone()),
        }
    }

    fn place(&self, anchor: &Anchor, range: Range<u32>) -> Answer<Rect<Stage>> {
        let mut whole: Option<Rect<AtSpi>> = None;
        for run in anchor.letters.runs(range) {
            let extents = self.run_extents(anchor, &run)?;
            // One without a size is no place, and would stretch the others to the corner.
            if extents.is_empty() {
                return Ok(Rect::new(0.0, 0.0, 0.0, 0.0));
            }
            whole = Some(whole.map_or(extents, |w| w.union(&extents)));
        }
        self.answered.set(true);
        self.to_stage(anchor.reading, whole.ok_or(Silence::Refused)?)
    }

    /// What shows of the text: the window, cut by each thing around the text that scrolls.
    fn visible(&self, anchor: &Anchor) -> Option<Rect<Stage>> {
        let mut visible = self.seen.get()?.source.frame;
        let mut at: Option<Node> = anchor.letters.nodes().first().cloned();
        for _ in 0..HIGHEST {
            let Some(node) = at.filter(|node| *node != anchor.frame) else {
                break;
            };
            if self.ask(|host| host.is_viewport(&node)) == Ok(true)
                && let Ok(extents) = self.ask(|host| host.extents(&node, anchor.objects.ask()))
                && let Ok(extents) = self.to_stage(anchor.objects, extents)
                && !extents.is_empty()
            {
                visible = visible.intersection(&extents)?;
            }
            at = self.ask(|host| host.parent(&node)).ok().flatten();
        }
        Some(visible)
    }
}

#[cfg(test)]
impl<H> AppText<H> {
    pub(crate) fn host(&self) -> &H {
        &self.host
    }
}

impl<H: Host> TextSurface<Stage> for AppText<H> {
    fn bounds(&self, range: Range<u32>) -> Result<Rect<Stage>, SurfaceError> {
        Ok(self.with_anchor(|anchor| self.place(anchor, range))?)
    }

    fn string(&self, range: Range<u32>) -> Result<String, SurfaceError> {
        let read = |anchor: &Anchor| {
            let mut text = String::new();
            for run in anchor.letters.runs(range) {
                let part = self.ask(|host| host.text(&run.node, run.range.clone()))?;
                text.extend(part.chars().filter(|c| !is_artifact(*c)));
            }
            Ok(text)
        };
        Ok(self.with_anchor(read)?)
    }

    fn bounds_context(&self) -> Bounds<Stage> {
        self.look_again();
        self.monitors.replace(self.host.monitors());
        let visible = self
            .with_anchor(|anchor| {
                self.look_at_window(anchor)?;
                Ok(self.visible(anchor))
            })
            .ok()
            .flatten();
        Bounds {
            element: None,
            visible,
            screens: self
                .monitors
                .borrow()
                .as_ref()
                .map(Monitors::frames)
                .unwrap_or_default(),
            scale: self
                .seen
                .get()
                .map_or(Scale::ONE, |seen| points(&seen.source.display)),
        }
    }

    fn window(&self) -> WindowState<Stage> {
        let nowhere = |onscreen| WindowState {
            frame: None,
            onscreen,
            occluders: Vec::new(),
        };
        if self.anchor.borrow().is_none() {
            // Not found yet, which says nothing about whether it shows.
            return nowhere(true);
        }
        self.with_anchor(|anchor| self.look_at_window(anchor))
            .ok()
            .flatten()
            .unwrap_or_else(|| nowhere(false))
    }

    fn window_ref(&self) -> WindowRef {
        match self.seen.get() {
            Some(seen) => WindowRef::new(seen.source),
            None => WindowRef::new(()),
        }
    }

    fn warming(&self) -> bool {
        let slow_to_start = self
            .anchor
            .borrow()
            .as_ref()
            .is_none_or(|anchor| anchor.toolkit == Toolkit::Browser);
        slow_to_start && !self.answered.get() && self.host.now() < self.warm_until
    }
}
