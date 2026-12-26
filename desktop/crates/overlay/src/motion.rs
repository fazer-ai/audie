//! Values that change over time. Nothing here reads a clock.

use std::time::{Duration, Instant};

/// The shortest time between two pictures: 30 a second.
pub(crate) const FRAME: Duration = Duration::from_nanos(1_000_000_000 / 30);

/// A value on its way from one place to another, fast at first.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Tween {
    from: f32,
    to: f32,
    start: Instant,
    time: Duration,
}

impl Tween {
    pub(crate) fn still(at: f32, now: Instant) -> Self {
        Self {
            from: at,
            to: at,
            start: now,
            time: Duration::ZERO,
        }
    }

    /// Leaves from wherever it is.
    pub(crate) fn go(&mut self, to: f32, now: Instant, time: Duration) {
        // Told to be there at once, it does not finish the way it was on.
        if to != self.to || time.is_zero() {
            *self = Self {
                from: self.at(now),
                to,
                start: now,
                time,
            };
        }
    }

    pub(crate) fn to(&self) -> f32 {
        self.to
    }

    pub(crate) fn at(&self, now: Instant) -> f32 {
        if !self.moving(now) {
            return self.to;
        }
        let passed = now.saturating_duration_since(self.start).as_secs_f32();
        let left = 1.0 - passed / self.time.as_secs_f32();
        self.to + (self.from - self.to) * left.powi(3)
    }

    pub(crate) fn moving(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.start) < self.time
    }

    /// The larger of the two ends while it moves.
    pub(crate) fn largest(&self, now: Instant) -> f32 {
        if self.moving(now) {
            self.from.max(self.to)
        } else {
            self.to
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIME: Duration = Duration::from_millis(200);

    #[test]
    fn a_tween_arrives_and_stays() {
        let start = Instant::now();
        let mut tween = Tween::still(10.0, start);
        assert!(!tween.moving(start));
        tween.go(20.0, start, TIME);
        assert_eq!(tween.at(start), 10.0);
        let half = tween.at(start + TIME / 2);
        assert!((15.0..20.0).contains(&half), "{half}");
        assert_eq!(tween.at(start + TIME), 20.0);
        assert!(!tween.moving(start + TIME));
    }

    #[test]
    fn a_change_of_mind_does_not_jump() {
        let start = Instant::now();
        let mut tween = Tween::still(0.0, start);
        tween.go(100.0, start, TIME);
        let turn = start + TIME / 4;
        let before = tween.at(turn);
        tween.go(0.0, turn, TIME);
        assert_eq!(tween.at(turn), before);
        assert_eq!(tween.largest(turn), before);
        assert_eq!(tween.at(turn + TIME), 0.0);
    }

    #[test]
    fn asking_for_the_same_place_does_not_start_again() {
        let start = Instant::now();
        let mut tween = Tween::still(0.0, start);
        tween.go(1.0, start, TIME);
        tween.go(1.0, start + TIME / 2, TIME);
        assert!(!tween.moving(start + TIME));
    }
}
