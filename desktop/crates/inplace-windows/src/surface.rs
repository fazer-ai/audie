//! The text of a selection and where it is on screen, for the highlight to follow.

use std::cell::{Cell, OnceCell, RefCell};
use std::ops::Range;
use std::time::{Duration, Instant};

use audie_inplace::ink::WordFont;
use audie_inplace::space::{Physical, Rect};
use audie_inplace::{Bounds, SurfaceError, TextSurface, WindowRef, WindowState};

use crate::face::highlight_points;
use crate::host::{Answer, Desktop, Element, Passage, Source};
use crate::locate::Located;
use crate::walk::Walk;

/// How long one question may take, however many calls it needs. Each call has a limit of its own,
/// which the last one can add to this.
const QUESTION_LIMIT: Duration = Duration::from_millis(300);
/// How long an app may take to say where its first word is: up to 7 s in a Chromium page with
/// thousands of paragraphs.
const WARM_LIMIT: Duration = Duration::from_secs(10);
/// What an app gives for text that does not show, when it gives something, is one pixel wide.
const ONE_PIXEL: f64 = 1.0;
/// The space the Notepad of Windows 11 leaves above its text, at 100%. The rectangle of a word on the
/// first line covers it too, whatever the zoom of the text.
const NOTEPAD_MARGIN: f64 = 16.0;
/// For text that does not show.
const NOWHERE: Rect<Physical> = Rect::new(0.0, 0.0, 0.0, 0.0);

pub(crate) struct Surface<D: Desktop> {
    desktop: D,
    element: D::Element,
    walk: RefCell<Walk<<D::Element as Element>::Passage>>,
    source: Source,
    /// The old edit control gives rectangles as tall as its font, which leaves out the feet of the
    /// letters.
    short_lines: bool,
    /// The Notepad of Windows 11, for [`NOTEPAD_MARGIN`].
    margin_above: bool,
    /// How tall a line of it is. It has one font.
    line_height: OnceCell<Option<f64>>,
    located_at: Instant,
    /// The app gave a rectangle already.
    shown: Cell<bool>,
}

impl<D: Desktop> Surface<D> {
    pub(crate) fn new(desktop: D, located: Located<D::Element>) -> Self {
        let class = located.element.class().to_ascii_lowercase();
        let framework = located.element.framework();
        // The Notepad of Windows 11 has a rich edit too, drawn by Direct2D.
        let gdi_text = matches!(framework.as_str(), "Win32" | "WinForm")
            && class.contains("edit")
            && !class.contains("d2d");
        Self {
            source: Source::new(located.window, gdi_text),
            short_lines: gdi_text && !class.contains("rich"),
            margin_above: class.contains("richeditd2dpt"),
            line_height: OnceCell::new(),
            located_at: desktop.now(),
            shown: Cell::new(false),
            walk: RefCell::new(Walk::new(located.text, located.selection)),
            element: located.element,
            desktop,
        }
    }

    /// Asks the passage of a range, `Ok(None)` for one of only spaces.
    fn ask<T>(
        &self,
        range: Range<u32>,
        question: impl FnOnce(&<D::Element as Element>::Passage) -> Answer<T>,
    ) -> Answer<Option<T>> {
        let until = self.desktop.now() + QUESTION_LIMIT;
        let late = || self.desktop.now() >= until;
        let mut walk = self.walk.borrow_mut();
        walk.place(range, &late)?.map(question).transpose()
    }

    /// The rectangle without the space above the text, on the first line of Notepad.
    fn below_margin(&self, rect: Rect<Physical>) -> Rect<Physical> {
        if !self.margin_above {
            return rect;
        }
        let margin = self.desktop.scale(self.source.window).of(NOTEPAD_MARGIN);
        // What is left of a line cut by the top of the window has no margin in it.
        let on_top = rect.h > margin * 1.5
            && self
                .element
                .frame()
                .is_some_and(|frame| (rect.y - frame.y).abs() < ONE_PIXEL);
        if on_top {
            Rect::new(rect.x, rect.y + margin, rect.w, rect.h - margin)
        } else {
            rect
        }
    }

    /// The rectangle down to the end of the line, where the app stops short of it.
    fn whole_line(&self, rect: Rect<Physical>) -> Rect<Physical> {
        if !self.short_lines {
            return rect;
        }
        let height = self.line_height.get_or_init(|| {
            let font = self.walk.borrow().selection().font()?;
            let size = self
                .desktop
                .scale(self.source.window)
                .of(highlight_points(font.points));
            self.desktop.line_height(&font.face, size)
        });
        Rect::new(rect.x, rect.y, rect.w, height.unwrap_or(0.0).max(rect.h))
    }
}

impl<D: Desktop> TextSurface<Physical> for Surface<D> {
    fn bounds(&self, range: Range<u32>) -> Result<Rect<Physical>, SurfaceError> {
        let rects = self.ask(range, Passage::rects)?.unwrap_or_default();
        let Some(rect) = first_line(&rects) else {
            return Ok(NOWHERE);
        };
        self.shown.set(true);
        Ok(self.whole_line(self.below_margin(rect)))
    }

    fn string(&self, range: Range<u32>) -> Result<String, SurfaceError> {
        Ok(self.ask(range, Passage::text)?.unwrap_or_default())
    }

    fn font(&self, range: Range<u32>) -> Option<WordFont> {
        let font = self.ask(range, |p| Ok(p.font())).ok()???;
        Some(WordFont {
            name: font.face.name(),
            size: highlight_points(font.points),
            baseline: None,
        })
    }

    fn bounds_context(&self) -> Bounds<Physical> {
        self.walk.borrow_mut().forget_missing();
        let element = self.element.frame();
        let window = self.desktop.window(self.source.window).frame;
        let visible = match (element, window) {
            (Some(element), Some(window)) => Some(element.intersection(&window).unwrap_or(NOWHERE)),
            (one, other) => one.or(other),
        };
        Bounds {
            element,
            visible,
            screens: self.desktop.displays(),
            scale: self.desktop.scale(self.source.window),
        }
    }

    fn window(&self) -> WindowState<Physical> {
        let state = self.desktop.window(self.source.window);
        WindowState {
            onscreen: state.onscreen && !self.source.refused(),
            ..state
        }
    }

    fn window_ref(&self) -> WindowRef {
        WindowRef::new(self.source.clone())
    }

    fn warming(&self) -> bool {
        !self.shown.get()
            && self
                .desktop
                .now()
                .saturating_duration_since(self.located_at)
                < WARM_LIMIT
    }
}

/// The part of a word on its first line: an app gives one rectangle for each line and each style of
/// it, and one around two lines would cover other words.
fn first_line(rects: &[Rect<Physical>]) -> Option<Rect<Physical>> {
    let mut shown = rects.iter().filter(|r| r.w > ONE_PIXEL && r.h > ONE_PIXEL);
    let first = *shown.next()?;
    Some(
        shown
            .take_while(|r| (first.y..first.max_y()).contains(&(r.y + r.h / 2.0)))
            .fold(first, |line, r| line.union(r)),
    )
}
