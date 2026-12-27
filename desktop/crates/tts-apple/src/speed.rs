use std::ops::RangeInclusive;

use audie_speech::Speed;

use crate::voices::Family;

/// Speed and the `AVSpeechUtterance.rate` that gives it, from the length of one text read with the
/// compact Luciana and Samantha on macOS 27.3, which agree within 1%. The rate is not linear, and the
/// voice moves in steps: each point is the middle of one, so the nearest step is what comes out.
const POINTS: [(f32, f32); 24] = [
    (0.556, 0.0),
    (0.589, 0.03),
    (0.626, 0.07),
    (0.668, 0.12),
    (0.715, 0.18),
    (0.770, 0.25),
    (0.834, 0.32),
    (0.909, 0.40),
    (1.0, 0.50),
    (1.079, 0.52),
    (1.236, 0.54),
    (1.357, 0.56),
    (1.426, 0.58),
    (1.592, 0.60),
    (1.715, 0.62),
    (1.831, 0.64),
    (1.960, 0.66),
    (2.109, 0.69),
    (2.282, 0.72),
    (2.492, 0.76),
    (2.807, 0.81),
    (3.122, 0.86),
    (3.516, 0.93),
    (4.043, 1.0),
];

/// The speeds the voice with this id reaches by itself. A request outside of it is read at the nearer
/// end, and the caller has to stretch the sound for the rest.
#[must_use]
pub fn speed_range(voice: &str) -> RangeInclusive<Speed> {
    let (slowest, fastest) = match Family::of(voice) {
        Family::Compact => (56, 404),
        // Asked to slow down, a Siri voice reads at its normal speed.
        Family::Siri => (100, 340),
        // Lower rates sound the same as the one for 0.82x on an enhanced voice.
        Family::Other => (82, 340),
    };
    Speed(slowest)..=Speed(fastest)
}

/// The `AVSpeechUtterance.rate` that gets the voice closest to `speed`.
pub(crate) fn rate(voice: &str, speed: Speed) -> f32 {
    let range = speed_range(voice);
    let speed = speed.clamp(*range.start(), *range.end()).factor();
    let mut rate = POINTS[0].1;
    // The last pair that starts below the speed is the one around it.
    for pair in POINTS.windows(2) {
        let ((s0, r0), (s1, r1)) = (pair[0], pair[1]);
        if speed > s0 {
            rate = r0 + (speed - s0) / (s1 - s0) * (r1 - r0);
        }
    }
    rate
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMPACT: &str = "com.apple.voice.compact.pt-BR.Luciana";
    const PREMIUM: &str = "com.apple.voice.premium.pt-BR.Luciana";
    const SIRI: &str = "com.apple.siri.natural.Sandra";

    #[test]
    fn the_normal_speed_is_the_default_rate_of_the_system() {
        for voice in [COMPACT, PREMIUM, SIRI] {
            assert_eq!(rate(voice, Speed::NORMAL), 0.5, "{voice}");
        }
    }

    #[test]
    fn a_measured_speed_gives_the_rate_it_was_measured_at() {
        assert!((rate(COMPACT, Speed(159)) - 0.6).abs() < 1e-3);
        assert!((rate(COMPACT, Speed(77)) - 0.25).abs() < 1e-3);
    }

    #[test]
    fn each_kind_of_voice_stops_at_what_it_reaches() {
        assert!(rate(COMPACT, Speed(50)) < 0.01);
        assert!(rate(COMPACT, Speed(450)) > 0.99);
        assert_eq!(rate(PREMIUM, Speed(50)), rate(PREMIUM, Speed(82)));
        assert_eq!(rate(PREMIUM, Speed(450)), rate(PREMIUM, Speed(340)));
        assert_eq!(rate(SIRI, Speed(50)), 0.5);
        assert_eq!(speed_range(SIRI), Speed(100)..=Speed(340));
    }

    #[test]
    fn faster_never_lowers_the_rate_nor_leaves_what_the_system_takes() {
        for voice in [COMPACT, PREMIUM, SIRI] {
            let rates: Vec<f32> = (0..=1_000).map(|s| rate(voice, Speed(s))).collect();
            assert!(rates.is_sorted(), "{voice}");
            assert!(rates.iter().all(|r| (0.0..=1.0).contains(r)), "{voice}");
        }
    }
}
