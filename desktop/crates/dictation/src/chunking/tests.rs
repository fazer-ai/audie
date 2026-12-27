use std::num::NonZeroUsize;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::SAMPLE_RATE;

const FRAME: usize = 512;

fn samples(seconds: f64) -> usize {
    (seconds * SAMPLE_RATE as f64).round() as usize
}

/// A position in tenths of a second.
fn tenths(samples: usize) -> f64 {
    (samples as f64 / SAMPLE_RATE as f64 * 10.0).round() / 10.0
}

/// Speech everywhere except in the given pauses, in seconds.
fn scores_with_pauses(seconds: f64, pauses: &[(f64, f64)]) -> Vec<f32> {
    (0..samples(seconds) / FRAME)
        .map(|index| {
            let at = (index * FRAME) as f64 / SAMPLE_RATE as f64;
            let paused = pauses.iter().any(|&(start, end)| at >= start && at < end);
            if paused { 0.0 } else { 1.0 }
        })
        .collect()
}

fn plan(seconds: f64, pauses: &[(f64, f64)]) -> Vec<f64> {
    let len = samples(seconds);
    let segments = speech_segments(&scores_with_pauses(seconds, pauses), FRAME, len);
    plan_cuts(&cut_candidates(&segments, len), len, 0)
        .into_iter()
        .map(tenths)
        .collect()
}

fn lengths(chunks: &[Vec<f32>]) -> Vec<usize> {
    chunks.iter().map(Vec::len).collect()
}

/// Where every chunk but the last ends.
fn cuts(chunks: &[Vec<f32>]) -> Vec<f64> {
    let mut end = 0;
    chunks[..chunks.len().saturating_sub(1)]
        .iter()
        .map(|chunk| {
            end += chunk.len();
            tenths(end)
        })
        .collect()
}

#[test]
fn cuts_prefer_long_pauses_near_30_seconds() {
    assert!(plan(40.0, &[(20.0, 21.0)]).is_empty());
    // A pause of 1 s at 28 beats a short one right at 30. 41.5 s remain, so it cuts again.
    assert_eq!(
        plan(70.0, &[(28.0, 29.0), (30.0, 30.2), (55.0, 56.0)]),
        [28.5, 55.5]
    );
    // Going 3 s over the target is worse than falling 4 s short.
    assert_eq!(plan(70.0, &[(25.5, 26.5), (32.5, 33.5)]), [26.0, 33.0]);
    assert_eq!(plan(100.0, &[]), [40.0, 80.0]);
    // A pause less than 5 s in is never used.
    assert_eq!(plan(60.0, &[(2.0, 3.0)]), [40.0]);
}

#[test]
fn cuts_avoid_leaving_a_short_last_chunk() {
    // The pause at 38 s would leave 4 s, so the weaker one at 10 s wins.
    assert_eq!(plan(42.0, &[(9.8, 10.2), (37.5, 38.5)]), [10.0]);
    assert_eq!(plan(84.0, &[]), [40.0, 62.0]);
    // Leaving a short rest still beats cutting in the middle of a word.
    assert_eq!(plan(40.5, &[(38.8, 39.2)]), [39.0]);
}

#[derive(Clone, Default)]
struct Counts {
    loaded: Arc<AtomicUsize>,
    scored: Arc<AtomicUsize>,
}

/// Scores each frame with its first sample, so a clip carries its own probabilities. Fails on
/// call number `fail_on`, from 0.
struct Scripted {
    scored: Arc<AtomicUsize>,
    calls: usize,
    fail_on: Option<usize>,
}

impl SpeechDetector for Scripted {
    fn frame_samples(&self) -> NonZeroUsize {
        NonZeroUsize::new(FRAME).unwrap()
    }

    fn score(&mut self, frames: &[f32]) -> Result<Vec<f32>, VadError> {
        assert!(frames.len().is_multiple_of(FRAME), "whole frames only");
        self.calls += 1;
        if self.fail_on == Some(self.calls - 1) {
            return Err(VadError::Detector("scripted".into()));
        }
        self.scored
            .fetch_add(frames.len() / FRAME, Ordering::Relaxed);
        Ok(frames.chunks(FRAME).map(|frame| frame[0]).collect())
    }

    fn reset(&mut self) {}
}

fn chunker(fail_on: Option<usize>) -> (Chunker, Counts) {
    let counts = Counts::default();
    let seen = counts.clone();
    let load = move || {
        seen.loaded.fetch_add(1, Ordering::Relaxed);
        let detector: Box<dyn SpeechDetector> = Box::new(Scripted {
            scored: Arc::clone(&seen.scored),
            calls: 0,
            fail_on,
        });
        Ok(detector)
    };
    (Chunker::new(Box::new(load)), counts)
}

/// Audio whose every frame holds its own score.
fn clip(scores: &[f32]) -> Vec<f32> {
    scores.iter().flat_map(|&score| [score; FRAME]).collect()
}

fn long_clip() -> Vec<f32> {
    clip(&scores_with_pauses(100.0, &[(29.0, 30.0), (58.0, 59.0)]))
}

#[test]
fn live_chunks_arrive_before_the_end_with_the_same_cuts() {
    // With a partial last frame, which is scored padded.
    let mut pcm = long_clip();
    pcm.extend([1.0; 100]);
    let (mut once, _) = chunker(None);
    let mut offline = once.push(&pcm[..]);
    offline.extend(once.finish().chunks);
    // The middles of the pauses, then the 41.5 s left split evenly.
    assert_eq!(cuts(&offline), [29.5, 58.5, 79.3]);

    // Pieces that split frames, as a recorder's do.
    let (mut chunker, counts) = chunker(None);
    let mut live = Vec::new();
    for piece in pcm.chunks(FRAME * 3 + 7) {
        live.extend(chunker.push(piece));
    }
    // Only audio past 45 s is cut before the end.
    assert_eq!(live.len(), 2);
    assert_eq!(chunker.samples(), pcm.len());
    live.extend(chunker.finish().chunks);
    assert_eq!(lengths(&live), lengths(&offline));
    assert_eq!(live.concat(), pcm, "every sample once, in order");

    assert_eq!(counts.loaded.load(Ordering::Relaxed), 1);
    assert_eq!(
        counts.scored.load(Ordering::Relaxed),
        pcm.len().div_ceil(FRAME),
        "each frame scored once"
    );
}

#[test]
fn live_cuts_wait_for_a_pause_to_end() {
    // At 45 s the pause so far would give a cut at 39.5 s. The middle of the whole pause, 42 s,
    // is out of reach, so the plan cuts at 40 s.
    let pcm = clip(&scores_with_pauses(90.0, &[(34.0, 50.0)]));
    let (mut chunker, _) = chunker(None);
    let mut live = Vec::new();
    for piece in pcm.chunks(16 * FRAME) {
        live.extend(chunker.push(piece));
    }
    live.extend(chunker.finish().chunks);
    assert_eq!(
        lengths(&live),
        [samples(40.0), samples(40.0), pcm.len() - samples(80.0)]
    );
}

#[test]
fn audio_that_is_one_chunk_never_loads_a_detector() {
    let pcm = clip(&scores_with_pauses(40.0, &[(20.0, 21.0)]));
    let (mut chunker, counts) = chunker(None);
    for frame in pcm.chunks(FRAME) {
        assert!(chunker.push(frame).is_empty());
    }
    assert_eq!(lengths(&chunker.finish().chunks), [pcm.len()]);
    assert_eq!(counts.loaded.load(Ordering::Relaxed), 0);
}

#[test]
fn no_audio_is_no_chunk() {
    let (chunker, _) = chunker(None);
    let last = chunker.finish();
    assert!(last.chunks.is_empty());
    assert!(last.failure.is_none());
}

#[test]
fn a_failure_leaves_the_rest_in_one_piece() {
    // The second call comes after the first chunk is out.
    let pcm = long_clip();
    let (mut chunker, _) = chunker(Some(1));
    let mut chunks = Vec::new();
    for frame in pcm.chunks(FRAME) {
        chunks.extend(chunker.push(frame));
    }
    assert_eq!(chunks.len(), 1);
    assert!(chunker.failure().is_some());
    let last = chunker.finish();
    assert!(matches!(last.failure, Some(VadError::Detector(_))));
    chunks.extend(last.chunks);
    assert_eq!(cuts(&chunks), [29.5]);
    assert_eq!(chunks.concat(), pcm, "no audio lost");
}

#[test]
fn a_detector_that_does_not_load_leaves_the_audio_whole() {
    let mut chunker = Chunker::new(Box::new(|| Err(VadError::Detector("no model".into()))));
    let pcm = long_clip();
    assert!(chunker.push(&pcm[..]).is_empty());
    let last = chunker.finish();
    assert_eq!(lengths(&last.chunks), [pcm.len()]);
    assert!(last.failure.is_some());
}
