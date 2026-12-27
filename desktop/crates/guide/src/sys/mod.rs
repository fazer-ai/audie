//! The guide on screen. All of it runs on the main thread, on a timer: macOS tells nobody when the
//! settings move nor when a permission changes.

mod settings;
mod window;

use std::cell::RefCell;

use audie_platform::Access;
use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_foundation::{NSRunLoop, NSRunLoopCommonModes, NSTimer};

use crate::page::{Guide, Kind, Line, Page};
use window::Window;

const TICK: f64 = 0.25;
/// Two minutes for the settings to open: before macOS 27.3 the person first answers a question.
const PATIENCE: u32 = 480;
/// Two seconds with no settings on screen: the person closed them.
const GONE: u32 = 8;
/// Long enough to read that it worked.
const GOODBYE: u32 = 10;

pub struct Request {
    pub kind: Kind,
    pub words: Box<dyn Fn(Line) -> String>,
    /// The answer of the system now.
    pub access: Box<dyn Fn() -> Access>,
    /// The permission was given, and the guide has left.
    pub on_given: Box<dyn FnOnce(MainThreadMarker)>,
}

struct Running {
    request: Request,
    guide: Guide,
    window: Window,
    shown: Option<Page>,
    _clock: Clock,
    /// Ticks since the settings were last there, or since the start.
    absent: u32,
    was_there: bool,
    since_given: u32,
}

thread_local! {
    static RUNNING: RefCell<Option<Running>> = const { RefCell::new(None) };
}

/// Shows the guide as soon as the settings are on screen. A guide that was up gives its place.
pub fn start(request: Request, main: MainThreadMarker) {
    let running = Running {
        guide: Guide::new(request.kind, (request.access)()),
        request,
        window: Window::new(main),
        shown: None,
        _clock: Clock::start(),
        absent: 0,
        was_there: false,
        since_given: 0,
    };
    RUNNING.set(Some(running));
}

fn tick() {
    let Some(main) = MainThreadMarker::new() else {
        return;
    };
    let ended = RUNNING.with_borrow_mut(|slot| {
        let is_over = slot.as_mut().is_some_and(|running| running.is_over(main));
        if is_over { slot.take() } else { None }
    });
    let Some(running) = ended else { return };
    let is_given = running.guide.is_done();
    let on_given = running.request.on_given;
    if is_given {
        on_given(main);
    }
}

impl Running {
    /// One look at everything. True when there is nothing left to guide.
    fn is_over(&mut self, main: MainThreadMarker) -> bool {
        if self.was_there && !self.window.is_open() {
            return true;
        }
        let settings = settings::windows();
        let sheets = settings.as_ref().map(|s| s.sheets.as_slice());
        self.guide
            .look(sheets.unwrap_or_default(), (self.request.access)());
        if self.guide.is_done() {
            self.since_given += 1;
            if !self.was_there || self.since_given > GOODBYE {
                return true;
            }
        }
        if let Some(settings) = settings {
            self.absent = 0;
            self.show(main);
            self.window.follow(settings.main, main);
            if !self.was_there {
                self.was_there = true;
                self.window.open();
            }
            return false;
        }
        if self.guide.is_done() {
            self.show(main);
            return false;
        }
        self.absent += 1;
        self.absent > if self.was_there { GONE } else { PATIENCE }
    }

    fn show(&mut self, main: MainThreadMarker) {
        let page = self.guide.page();
        if self.shown.as_ref() == Some(&page) {
            return;
        }
        tracing::info!(step = page.now, note = ?page.note, "the guide of the permission moved");
        self.window.draw(&page, &self.request.words, main);
        self.shown = Some(page);
    }
}

/// The timer, which goes with its guide.
struct Clock(Retained<NSTimer>);

impl Clock {
    #[allow(
        unsafe_code,
        reason = "the block of a timer is not checked for its thread"
    )]
    fn start() -> Self {
        let tick = RcBlock::new(|_| tick());
        // SAFETY: the block captures nothing, and the timer only goes on the loop of this thread.
        let timer = unsafe { NSTimer::timerWithTimeInterval_repeats_block(TICK, true, &tick) };
        // SAFETY: a constant of the framework, set before any code of ours runs.
        let mode = unsafe { NSRunLoopCommonModes };
        // SAFETY: the timer is valid, and this is the loop of the thread it was made on.
        unsafe { NSRunLoop::currentRunLoop().addTimer_forMode(&timer, mode) };
        Self(timer)
    }
}

impl Drop for Clock {
    fn drop(&mut self) {
        self.0.invalidate();
    }
}
