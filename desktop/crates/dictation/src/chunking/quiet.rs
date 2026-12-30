//! Cutting without a detector, for a file: at its quietest moment every half a minute.

use std::ops::Range;

use crate::SAMPLE_RATE;

/// Where a chunk may end.
const WINDOW: Range<usize> = 20 * SAMPLE_RATE..30 * SAMPLE_RATE;
/// A last chunk this short has too little around it to be understood.
const SHORTEST_REST: usize = 5 * SAMPLE_RATE;
/// Loudness is compared in steps of 20 ms, over the 300 ms around each.
const STEP: usize = SAMPLE_RATE / 50;
const STEPS: usize = 15;

/// Cuts sound that is read faster than it is spoken, with no more than one chunk in memory.
///
/// Every sample comes out once and in order. The end can be up to 35 seconds long.
#[derive(Default)]
pub struct QuietCutter {
    pending: Vec<f32>,
}

impl QuietCutter {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds sound to the end.
    pub fn push(&mut self, pcm: &[f32]) {
        self.pending.extend_from_slice(pcm);
    }

    /// The next chunk, once there is enough sound after it.
    pub fn next_chunk(&mut self) -> Option<Vec<f32>> {
        if self.pending.len() < WINDOW.end + SHORTEST_REST {
            return None;
        }
        let cut = WINDOW.start + quietest(&self.pending[WINDOW]);
        let rest = self.pending.split_off(cut);
        Some(std::mem::replace(&mut self.pending, rest))
    }

    /// What is left. None when there is nothing.
    #[must_use]
    pub fn finish(self) -> Option<Vec<f32>> {
        (!self.pending.is_empty()).then_some(self.pending)
    }
}

/// The middle of the quietest 300 ms.
fn quietest(pcm: &[f32]) -> usize {
    let powers: Vec<f32> = pcm
        .as_chunks::<STEP>()
        .0
        .iter()
        .map(|step| step.iter().map(|sample| sample * sample).sum())
        .collect();
    let around = powers.windows(STEPS).map(|steps| steps.iter().sum::<f32>());
    let (first, _) = around
        .enumerate()
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .unwrap_or_default();
    first * STEP + STEPS * STEP / 2
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seconds(at: f64) -> usize {
        (at * SAMPLE_RATE as f64) as usize
    }

    /// A voice that says something all the time, with breaths where it is a tenth as loud.
    fn speech(length: f64, breaths: &[f64]) -> Vec<f32> {
        let mut pcm: Vec<f32> = (0..seconds(length))
            .map(|at| (at as f32 * 0.08).sin() * 0.5)
            .collect();
        for &breath in breaths {
            for sample in &mut pcm[seconds(breath)..seconds(breath + 0.4)] {
                *sample *= 0.1;
            }
        }
        pcm
    }

    fn cut(pcm: &[f32], piece: usize) -> Vec<Vec<f32>> {
        let (mut cutter, mut chunks) = (QuietCutter::new(), Vec::new());
        for piece in pcm.chunks(piece) {
            cutter.push(piece);
            while let Some(chunk) = cutter.next_chunk() {
                chunks.push(chunk);
            }
        }
        chunks.extend(cutter.finish());
        chunks
    }

    #[test]
    fn it_cuts_in_the_breath_and_loses_nothing() {
        // The one at 5 seconds is too early to end a chunk.
        let pcm = speech(80.0, &[5.0, 23.0, 51.0]);
        let chunks = cut(&pcm, 1_000);
        assert_eq!(chunks.concat(), pcm);
        let first = chunks[0].len();
        assert!((seconds(23.05)..seconds(23.35)).contains(&first));
        let second = first + chunks[1].len();
        assert!((seconds(51.05)..seconds(51.35)).contains(&second));
        // However it arrives.
        assert_eq!(cut(&pcm, pcm.len()), chunks);
    }

    #[test]
    fn the_end_is_never_a_crumb_nor_too_long() {
        for length in [0.5, 30.0, 31.0, 34.9, 35.1, 61.0, 94.0] {
            let chunks = cut(&speech(length, &[]), 4_000);
            let last = chunks.last().unwrap().len();
            assert!(last <= WINDOW.end + SHORTEST_REST, "{length}");
            assert!(chunks.len() == 1 || last >= SHORTEST_REST, "{length}");
        }
        assert!(cut(&[], 1).is_empty());
    }
}
