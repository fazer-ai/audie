//! Which pauses to cut at.

use std::ops::Range;

use crate::SAMPLE_RATE;

const TARGET_SECONDS: f64 = 30.0;
/// Audio up to this long is decoded in one piece.
pub(super) const MAX_CHUNK: usize = 40 * SAMPLE_RATE;
const MIN_CHUNK: usize = 5 * SAMPLE_RATE;
/// While recording, a cut is final once this much audio past its window is scored: no cut in the
/// window can then leave a short rest, so live cuts match the plan for the whole clip.
pub(super) const LOOKAHEAD: usize = MIN_CHUNK;

/// The middle of a pause, where a chunk may end.
#[derive(Clone, Copy)]
pub(super) struct CutCandidate {
    cut: usize,
    pause_seconds: f64,
}

/// One candidate per pause, in order, with the silences at both ends included.
pub(super) fn cut_candidates(segments: &[Range<usize>], samples: usize) -> Vec<CutCandidate> {
    let mut candidates = Vec::new();
    let mut silence_start = 0;
    let end = samples..samples;
    for segment in segments.iter().chain(std::iter::once(&end)) {
        if segment.start > silence_start {
            candidates.push(CutCandidate {
                cut: usize::midpoint(silence_start, segment.start),
                pause_seconds: seconds(segment.start - silence_start),
            });
        }
        silence_start = silence_start.max(segment.end);
    }
    candidates
}

/// Where to cut audio of `samples`, from `from` on. `candidates` must be in order.
///
/// Greedy, left to right: each cut is the best pause 5 to 40 seconds after the last one, long
/// pauses near 30 seconds first, leaving at least 5 seconds when any pause allows it. Without a
/// pause it cuts at 40 seconds, or halfway when that would leave less than 5.
pub(super) fn plan_cuts(candidates: &[CutCandidate], samples: usize, from: usize) -> Vec<usize> {
    let mut cuts = Vec::new();
    let mut start = from;
    while samples - start > MAX_CHUNK {
        let first = candidates.partition_point(|candidate| candidate.cut < start + MIN_CHUNK);
        let window = candidates[first..]
            .iter()
            .take_while(|candidate| candidate.cut <= start + MAX_CHUNK);

        let mut best: Option<(usize, f64)> = None;
        let mut leaves_short_rest: Option<(usize, f64)> = None;
        for candidate in window {
            let slot = if samples - candidate.cut >= MIN_CHUNK {
                &mut best
            } else {
                &mut leaves_short_rest
            };
            let score = score(candidate, start);
            if slot.is_none_or(|(_, top)| score > top) {
                *slot = Some((candidate.cut, score));
            }
        }
        start = best
            .or(leaves_short_rest)
            .map_or_else(|| cut_without_a_pause(start, samples), |(cut, _)| cut);
        cuts.push(start);
    }
    cuts
}

/// Up to a second of pause, minus the distance to the target. Going over costs twice as much as
/// falling short.
fn score(candidate: &CutCandidate, start: usize) -> f64 {
    let position = seconds(candidate.cut - start);
    let off_target = if position > TARGET_SECONDS {
        0.1 * (position - TARGET_SECONDS)
    } else {
        0.05 * (TARGET_SECONDS - position)
    };
    candidate.pause_seconds.min(1.0) - off_target
}

fn cut_without_a_pause(start: usize, samples: usize) -> usize {
    let rest = samples - start;
    if rest < MAX_CHUNK + MIN_CHUNK {
        start + rest / 2
    } else {
        start + MAX_CHUNK
    }
}

fn seconds(samples: usize) -> f64 {
    samples as f64 / SAMPLE_RATE as f64
}
