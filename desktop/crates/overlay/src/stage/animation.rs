use std::ops::Range;
use std::time::{Duration, Instant};

use super::meter::{BARS, Meter};
use crate::content::Content;
use crate::motion::Tween;
use crate::view::Action;

const APPEAR: Duration = Duration::from_millis(180);
const VANISH: Duration = Duration::from_millis(140);
const RESIZE: Duration = Duration::from_millis(220);
const SCROLL: Duration = Duration::from_millis(260);
/// One turn of the light over the three dots.
const DOTS: Duration = Duration::from_millis(1_200);
const DOTS_DIM: f32 = 0.35;

/// All that changes in the picture of a [`Content`]. Two equal frames are the same picture.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Frame {
    /// 0 is hidden and 1 is there.
    pub presence: f32,
    /// How much of the content of the bar has come in.
    pub fade: f32,
    /// In points, and as large as the bar gets in the change of size going on, so the window does not
    /// change its size at each step.
    pub width: f32,
    pub height: f32,
    pub room: (f32, f32),
    pub meter: [f32; BARS],
    pub dots: [f32; 3],
    /// In lines.
    pub scroll: f32,
    pub word: Option<Range<usize>>,
    pub hover: Option<Action>,
    pub pressed: Option<Action>,
}

#[derive(Debug)]
pub(crate) struct Animation {
    presence: Tween,
    fade: Tween,
    width: Tween,
    height: Tween,
    scroll: Tween,
    dots: Instant,
    pub meter: Meter,
}

/// What the content has that moves by itself.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Moving {
    pub meter: bool,
    pub dots: bool,
}

impl Animation {
    pub(crate) fn new(now: Instant) -> Self {
        Self {
            presence: Tween::still(0.0, now),
            fade: Tween::still(1.0, now),
            width: Tween::still(0.0, now),
            height: Tween::still(0.0, now),
            scroll: Tween::still(0.0, now),
            dots: now,
            meter: Meter::new(now),
        }
    }

    pub(crate) fn appear(&mut self, now: Instant, still: bool) {
        self.presence.go(1.0, now, time(APPEAR, still));
    }

    pub(crate) fn vanish(&mut self, now: Instant, still: bool) {
        self.presence.go(0.0, now, time(VANISH, still));
    }

    pub(crate) fn vanishing(&self) -> bool {
        self.presence.to() == 0.0
    }

    pub(crate) fn gone(&self, now: Instant) -> bool {
        self.vanishing() && !self.presence.moving(now)
    }

    /// Another layout. A bar that was not up takes its size at once, and so does one that must not
    /// move. `news` is another kind of view, whose content comes in as the bar changes its size.
    pub(crate) fn lay(&mut self, content: &Content, news: bool, now: Instant, still: bool) {
        let still = still || self.gone(now);
        let resize = time(RESIZE, still);
        let resizes = content.width != self.width.at(now) || content.height != self.height.at(now);
        self.width.go(content.width, now, resize);
        self.height.go(content.height, now, resize);
        if still {
            self.fade = Tween::still(1.0, now);
        } else if news || resizes {
            self.fade = Tween::still(0.0, now);
            self.fade.go(1.0, now, resize);
        }
        if news {
            self.dots = now;
            self.meter = Meter::new(now);
        }
    }

    pub(crate) fn scroll_to(&mut self, line: usize, now: Instant, still: bool) {
        self.scroll.go(line as f32, now, time(SCROLL, still));
    }

    pub(crate) fn moving(&self, moving: Moving, now: Instant, still: bool) -> bool {
        [
            &self.presence,
            &self.fade,
            &self.width,
            &self.height,
            &self.scroll,
        ]
        .iter()
        .any(|tween| tween.moving(now))
            || (moving.meter && !self.meter.settled())
            || (moving.dots && !still)
    }

    pub(crate) fn frame(&mut self, moving: Moving, now: Instant, still: bool) -> Frame {
        self.meter.advance(now);
        Frame {
            presence: self.presence.at(now),
            fade: self.fade.at(now),
            width: self.width.at(now),
            height: self.height.at(now),
            room: (self.width.largest(now), self.height.largest(now)),
            meter: if moving.meter {
                self.meter.bars(still)
            } else {
                [0.0; BARS]
            },
            dots: if moving.dots && !still {
                dots(now.saturating_duration_since(self.dots))
            } else {
                [1.0; 3]
            },
            scroll: self.scroll.at(now),
            word: None,
            hover: None,
            pressed: None,
        }
    }
}

fn time(time: Duration, still: bool) -> Duration {
    if still { Duration::ZERO } else { time }
}

fn dots(passed: Duration) -> [f32; 3] {
    let turn = passed.as_secs_f32() / DOTS.as_secs_f32();
    std::array::from_fn(|dot| {
        let wave = ((turn - dot as f32 * 0.16) * std::f32::consts::TAU).cos();
        DOTS_DIM + (1.0 - DOTS_DIM) * (1.0 + wave) / 2.0
    })
}
