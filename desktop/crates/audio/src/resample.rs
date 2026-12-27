use rubato::audioadapter_buffers::direct::SequentialSlice;
use rubato::{Fft, FixedSync, Indexing, Resampler as _, WindowFunction};

use crate::AudioError;

/// Samples converted at a time.
const CHUNK: usize = 1024;

/// Changes the rate of one stretch of sound.
///
/// The filter's delay is taken out, so what comes out lines up with what went in, and
/// [`finish`](Self::finish) makes the length exactly that of the input at the new rate. The position
/// of a word depends on both.
pub struct Resampler {
    from: u64,
    to: u64,
    /// None when the rates are the same.
    fft: Option<Fft<f32>>,
    /// Input short of a whole chunk.
    input: Vec<f32>,
    /// Where a chunk is converted to.
    converted: Vec<f32>,
    /// Output still to throw away, which is only the filter filling up.
    delay: usize,
    taken: u64,
    given: u64,
}

impl Resampler {
    pub fn new(from: u32, to: u32) -> Result<Self, AudioError> {
        let fft = if from == to {
            None
        } else {
            Some(
                // One block a chunk and this window keep speech whole up to nine tenths of what the
                // lower rate can carry.
                Fft::new_custom(
                    from as usize,
                    to as usize,
                    CHUNK,
                    1,
                    1,
                    WindowFunction::BlackmanHarris2,
                    FixedSync::Input,
                )
                .map_err(AudioError::failed)?,
            )
        };
        Ok(Self {
            from: u64::from(from),
            to: u64::from(to),
            input: Vec::new(),
            converted: vec![0.0; fft.as_ref().map_or(0, |fft| fft.output_frames_max())],
            delay: fft.as_ref().map_or(0, |fft| fft.output_delay()),
            fft,
            taken: 0,
            given: 0,
        })
    }

    /// Takes more input and adds to `out` what is ready.
    pub fn push(&mut self, mut samples: &[f32], out: &mut Vec<f32>) -> Result<(), AudioError> {
        self.taken += samples.len() as u64;
        let Some(chunk) = self.fft.as_ref().map(|fft| fft.input_frames_next()) else {
            out.extend_from_slice(samples);
            return Ok(());
        };
        while !samples.is_empty() {
            let (now, later) = samples.split_at(samples.len().min(chunk - self.input.len()));
            self.input.extend_from_slice(now);
            samples = later;
            if self.input.len() == chunk {
                self.convert(u64::MAX, out)?;
            }
        }
        Ok(())
    }

    /// Adds to `out` what the filter still holds. Nothing goes in after this.
    pub fn finish(mut self, out: &mut Vec<f32>) -> Result<(), AudioError> {
        if self.fft.is_none() {
            return Ok(());
        }
        let total = (self.taken * self.to + self.from / 2) / self.from;
        while self.given < total {
            self.convert(total, out)?;
        }
        Ok(())
    }

    /// Converts `input`, with silence up to a whole chunk, and never gives more than `total`.
    fn convert(&mut self, total: u64, out: &mut Vec<f32>) -> Result<(), AudioError> {
        let Some(fft) = self.fft.as_mut() else {
            return Ok(());
        };
        let space = self.converted.len();
        let input =
            SequentialSlice::new(&self.input, 1, self.input.len()).map_err(AudioError::failed)?;
        let mut output =
            SequentialSlice::new_mut(&mut self.converted, 1, space).map_err(AudioError::failed)?;
        let partial = Indexing::new().partial_len(self.input.len());
        let (_, made) = fft
            .process_into_buffer(&input, &mut output, Some(&partial))
            .map_err(AudioError::failed)?;
        self.input.clear();

        let skipped = self.delay.min(made);
        self.delay -= skipped;
        let left = usize::try_from(total - self.given).unwrap_or(usize::MAX);
        let ready = &self.converted[skipped..made];
        let ready = &ready[..ready.len().min(left)];
        self.given += ready.len() as u64;
        out.extend_from_slice(ready);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(input: &[f32], from: u32, to: u32, piece: usize) -> Vec<f32> {
        let mut resampler = Resampler::new(from, to).unwrap();
        let mut out = Vec::new();
        for part in input.chunks(piece) {
            resampler.push(part, &mut out).unwrap();
        }
        resampler.finish(&mut out).unwrap();
        out
    }

    fn tone(hz: f64, rate: u32, samples: usize) -> Vec<f32> {
        (0..samples)
            .map(|i| ((std::f64::consts::TAU * hz * i as f64 / f64::from(rate)).sin() * 0.5) as f32)
            .collect()
    }

    fn rms(samples: &[f32]) -> f32 {
        (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
    }

    #[test]
    fn the_length_is_exact_for_the_rates_of_voices_and_devices() {
        for (from, to) in [
            (24_000, 48_000),
            (24_000, 44_100),
            (22_050, 48_000),
            (44_100, 48_000),
            (48_000, 16_000),
            (8_000, 192_000),
            (192_000, 8_000),
            (24_000, 24_000),
        ] {
            for len in [1_u64, 37, 1_024, 4_000, 50_001] {
                let out = run(&vec![0.25; len as usize], from, to, 1_000);
                let expected = (len * u64::from(to) + u64::from(from) / 2) / u64::from(from);
                assert_eq!(out.len() as u64, expected, "{from} to {to}, {len} samples");
            }
        }
    }

    #[test]
    fn a_click_stays_where_it_was() {
        for (from, to) in [(24_000, 48_000), (22_050, 44_100), (24_000, 44_100)] {
            let mut input = vec![0.0; 10_000];
            input[6_000] = 1.0;
            let out = run(&input, from, to, 480);
            let loudest = (0..out.len())
                .max_by(|a, b| out[*a].abs().total_cmp(&out[*b].abs()))
                .unwrap();
            let expected = 6_000 * to as usize / from as usize;
            assert!(
                loudest.abs_diff(expected) <= 2,
                "{from} to {to}: {loudest}, not {expected}"
            );
        }
    }

    #[test]
    fn speech_is_kept_and_what_the_new_rate_cannot_carry_is_not() {
        let kept = run(&tone(6_000.0, 48_000, 48_000), 48_000, 16_000, 480);
        assert!((rms(&kept[2_000..14_000]) - 0.354).abs() < 0.01);
        let folded = run(&tone(9_000.0, 48_000, 48_000), 48_000, 16_000, 480);
        assert!(rms(&folded[2_000..14_000]) < 0.001);
    }

    #[test]
    fn the_size_of_the_pieces_does_not_matter() {
        let input = tone(700.0, 24_000, 9_000);
        let whole = run(&input, 24_000, 48_000, input.len());
        for piece in [1, 13, 1_024, 4_096] {
            assert_eq!(run(&input, 24_000, 48_000, piece), whole);
        }
    }
}
