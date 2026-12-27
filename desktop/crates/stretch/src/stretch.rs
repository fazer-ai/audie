use std::num::{NonZeroU16, NonZeroU32};
use std::ops::Range;

use audie_speech::{SpeechError, Speed};
use wsola::{MAX_TEMPO, TimeStretch};

/// The slowest and the fastest reading. A request outside is read at the nearest one.
const SLOWEST: Speed = Speed(50);
const FASTEST: Speed = Speed(450);

/// Changes how fast a sound plays and not its pitch, as it comes.
pub struct Stretch {
    speed: Speed,
    /// One pass reaches [`MAX_TEMPO`] and two reach its square. None at the normal speed.
    passes: Vec<TimeStretch>,
}

impl Stretch {
    pub fn new(speed: Speed, rate: u32) -> Result<Self, SpeechError> {
        let tempo = speed.clamp(SLOWEST, FASTEST).factor();
        let count = if speed == Speed::NORMAL {
            0
        } else if tempo <= MAX_TEMPO {
            1
        } else {
            2
        };
        let rate = NonZeroU32::new(rate).ok_or_else(|| failed(&"no sample rate"))?;
        let passes = (0..count).map(|_| {
            let mut pass = TimeStretch::new(rate, NonZeroU16::MIN)?;
            pass.set_tempo(tempo.powf(1.0 / count as f32));
            Ok(pass)
        });
        Ok(Self {
            speed,
            passes: passes
                .collect::<Result<_, wsola::Error>>()
                .map_err(|e| failed(&e))?,
        })
    }

    /// Adds sound and gives what is ready. With `last`, all that is left.
    pub fn push(&mut self, sound: Vec<f32>, last: bool) -> Result<Vec<f32>, SpeechError> {
        self.passes.iter_mut().try_fold(sound, |sound, pass| {
            pass.push(&sound);
            if last {
                pass.set_draining();
            }
            pull_all(pass).map_err(|error| failed(&error))
        })
    }

    /// Where a moment of the sound is after the change.
    #[must_use]
    pub fn place(&self, samples: &Range<u64>) -> Range<u64> {
        place(self.speed, samples)
    }
}

pub(crate) fn place(speed: Speed, samples: &Range<u64>) -> Range<u64> {
    let tempo = f64::from(speed.clamp(SLOWEST, FASTEST).factor());
    let at = |sample: u64| (sample as f64 / tempo).round() as u64;
    at(samples.start)..at(samples.end)
}

fn pull_all(pass: &mut TimeStretch) -> Result<Vec<f32>, wsola::Error> {
    let mut out = Vec::new();
    let mut piece = vec![0.0; pass.min_output_buff_size() * 16];
    loop {
        match pass.pull(&mut piece) {
            Ok(0) | Err(wsola::Error::NotEnoughInput) => return Ok(out),
            Ok(count) => out.extend_from_slice(&piece[..count]),
            Err(error) => return Err(error),
        }
    }
}

fn failed(cause: &dyn std::fmt::Display) -> SpeechError {
    SpeechError::Failed {
        detail: format!("speed: {cause}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 24_000;
    const SPEEDS: [u16; 9] = [50, 75, 100, 125, 200, 300, 400, 401, 450];

    fn tone(samples: usize) -> impl Iterator<Item = f32> {
        (0..samples).map(|i| (i as f32 * 220.0 * std::f32::consts::TAU / RATE as f32).sin() * 0.5)
    }

    fn stretched(sound: &[f32], speed: u16, piece: usize) -> Vec<f32> {
        let mut stretch = Stretch::new(Speed(speed), RATE).unwrap();
        let mut out = Vec::new();
        for piece in sound.chunks(piece) {
            out.extend(stretch.push(piece.to_vec(), false).unwrap());
        }
        out.extend(stretch.push(Vec::new(), true).unwrap());
        out
    }

    #[test]
    fn every_speed_gives_its_length_and_keeps_the_pitch() {
        let sound: Vec<f32> = tone(RATE as usize * 5).collect();
        for speed in SPEEDS {
            let out = stretched(&sound, speed, 1_000);
            let expected = sound.len() as f32 / Speed(speed).factor();
            let off = (out.len() as f32 - expected).abs();
            assert!(off < 1_500.0, "{speed}: {} for {expected}", out.len());
            let waves = out.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0);
            let pitch = waves.count() as f32 * RATE as f32 / out.len() as f32;
            assert!((pitch - 220.0).abs() < 5.0, "{speed}: {pitch} Hz");
        }
    }

    #[test]
    fn the_normal_speed_changes_no_sample() {
        let sound: Vec<f32> = tone(5_000).collect();
        assert_eq!(stretched(&sound, 100, 700), sound);
    }

    #[test]
    fn the_pieces_the_sound_comes_in_do_not_matter() {
        let sound: Vec<f32> = tone(60_000).collect();
        for speed in SPEEDS {
            assert_eq!(
                stretched(&sound, speed, 777),
                stretched(&sound, speed, usize::MAX)
            );
        }
    }

    #[test]
    fn a_speed_out_of_range_is_the_nearest_one() {
        let sound: Vec<f32> = tone(24_000).collect();
        for (asked, read) in [(0, 50), (49, 50), (451, 450), (u16::MAX, 450)] {
            assert_eq!(
                stretched(&sound, asked, 999),
                stretched(&sound, read, 999),
                "{asked}"
            );
        }
    }

    /// The least the network gives is one frame for a phoneme and one for each silence.
    #[test]
    fn the_shortest_sound_is_not_lost() {
        let sound: Vec<f32> = tone(1_800).collect();
        for speed in SPEEDS {
            assert!(!stretched(&sound, speed, 1_800).is_empty(), "{speed}");
        }
    }

    /// Where `sound` is not silent. A silence is 20 ms or more.
    fn bursts(sound: &[f32]) -> Vec<Range<usize>> {
        let mut bursts: Vec<Range<usize>> = Vec::new();
        for (at, _) in sound.iter().enumerate().filter(|(_, s)| s.abs() > 0.05) {
            match bursts.last_mut() {
                Some(burst) if at - burst.end < RATE as usize / 50 => burst.end = at + 1,
                _ => bursts.push(at..at + 1),
            }
        }
        bursts
    }

    #[test]
    fn a_word_is_placed_where_it_is_heard() {
        // Ten words of a tone, each with a silence as long as it.
        let every = RATE as usize / 2;
        let mut sound = Vec::new();
        for word in 1..=10 {
            sound.extend(tone(every / 2));
            sound.resize(word * every, 0.0);
        }
        for speed in SPEEDS {
            let heard = bursts(&stretched(&sound, speed, 5_000));
            assert_eq!(heard.len(), 10, "{speed}");
            let stretch = Stretch::new(Speed(speed), RATE).unwrap();
            for (word, heard) in heard.iter().enumerate() {
                let start = (word * every) as u64;
                let placed = stretch.place(&(start..start + every as u64 / 2));
                let off = (placed.start.abs_diff(heard.start as u64))
                    .max(placed.end.abs_diff(heard.end as u64));
                // 25 ms, less than anybody sees.
                assert!(off < u64::from(RATE) / 40, "{speed}: {placed:?} {heard:?}");
            }
        }
    }
}
