//! The level of the voice as bars: the middle one moves first, and the others follow it outward.

use std::time::Instant;

use crate::motion::FRAME;

pub(crate) const BARS: usize = 13;
/// The steps the last bar is behind the middle one.
const DELAYS: usize = BARS / 2 + 1;
/// How tall each bar goes, from the middle outward. Uneven, or it looks like a machine.
const REACH: [f32; DELAYS] = [1.0, 0.74, 0.92, 0.62, 0.7, 0.44, 0.3];
/// How much of the way to the new level a step takes. A voice starts at once and dies down.
const RISE: f32 = 0.65;
const FALL: f32 = 0.22;
/// A difference nobody sees.
const SETTLED: f32 = 0.004;

#[derive(Debug)]
pub(crate) struct Meter {
    target: f32,
    /// The level at each step, the newest first.
    levels: [f32; DELAYS],
    stepped: Instant,
}

impl Meter {
    pub(crate) fn new(now: Instant) -> Self {
        Self {
            target: 0.0,
            levels: [0.0; DELAYS],
            stepped: now,
        }
    }

    pub(crate) fn level(&mut self, level: f32, now: Instant) {
        self.advance(now);
        // A NaN would stay in the smoothing for good.
        self.target = if level.is_finite() {
            level.clamp(0.0, 1.0)
        } else {
            0.0
        };
    }

    /// The steps up to `now`. A meter that was still has only the next one to take.
    pub(crate) fn advance(&mut self, now: Instant) {
        if self.settled() {
            self.stepped = self.stepped.max(now.checked_sub(FRAME).unwrap_or(now));
            return;
        }
        while !self.settled() && self.stepped + FRAME <= now {
            self.stepped += FRAME;
            let level = self.levels[0];
            let pace = if self.target > level { RISE } else { FALL };
            let next = level + (self.target - level) * pace;
            self.levels.rotate_right(1);
            self.levels[0] = if (next - self.target).abs() < SETTLED {
                self.target
            } else {
                next
            };
        }
    }

    pub(crate) fn settled(&self) -> bool {
        self.levels.iter().all(|level| *level == self.target)
    }

    /// How tall each bar is, from 0 to 1. `together` is the reduced motion: no wave.
    pub(crate) fn bars(&self, together: bool) -> [f32; BARS] {
        std::array::from_fn(|bar| {
            let away = bar.abs_diff(BARS / 2);
            REACH[away] * self.levels[if together { 0 } else { away }]
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(meter: &mut Meter, from: Instant, count: u32) -> Instant {
        let to = from + FRAME * count;
        meter.advance(to);
        to
    }

    #[test]
    fn a_voice_starts_in_the_middle_and_spreads() {
        let start = Instant::now();
        let mut meter = Meter::new(start);
        meter.level(1.0, start);
        let now = steps(&mut meter, start, 2);
        let bars = meter.bars(false);
        assert!(bars[BARS / 2] > 0.5);
        assert_eq!(bars[0], 0.0);
        steps(&mut meter, now, 30);
        assert!(meter.settled());
        assert_eq!(meter.bars(false)[BARS / 2], 1.0);
        assert!(meter.bars(false)[0] > 0.0);
    }

    #[test]
    fn both_sides_are_the_same() {
        let start = Instant::now();
        let mut meter = Meter::new(start);
        meter.level(0.6, start);
        steps(&mut meter, start, 4);
        let bars = meter.bars(false);
        let mut mirrored = bars;
        mirrored.reverse();
        assert_eq!(bars, mirrored);
    }

    #[test]
    fn it_falls_slower_than_it_rises() {
        let start = Instant::now();
        let mut meter = Meter::new(start);
        meter.level(1.0, start);
        let now = steps(&mut meter, start, 1);
        let rise = meter.levels[0];
        let now = steps(&mut meter, now, 40);
        meter.level(0.0, now);
        steps(&mut meter, now, 1);
        assert!(1.0 - meter.levels[0] < rise);
    }

    #[test]
    fn a_strange_level_does_not_stick() {
        let start = Instant::now();
        let mut meter = Meter::new(start);
        for level in [f32::NAN, f32::INFINITY, 4.0, -1.0] {
            meter.level(level, start);
            assert!((0.0..=1.0).contains(&meter.target));
        }
    }

    #[test]
    fn with_reduced_motion_there_is_no_wave() {
        let start = Instant::now();
        let mut meter = Meter::new(start);
        meter.level(1.0, start);
        steps(&mut meter, start, 1);
        assert!(meter.bars(true)[0] > 0.0);
        assert_eq!(meter.bars(false)[0], 0.0);
    }

    #[test]
    fn a_meter_that_was_still_does_not_jump_to_the_level() {
        let start = Instant::now();
        let mut meter = Meter::new(start);
        let later = start + FRAME * 300;
        meter.level(1.0, later);
        meter.advance(later);
        assert_eq!(meter.levels[0], RISE);
        assert_eq!(meter.levels[1], 0.0);
    }
}
