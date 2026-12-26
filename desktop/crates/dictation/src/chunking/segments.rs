//! Where the speech is, from per-frame probabilities.

use std::ops::Range;

use crate::SAMPLE_RATE;

// The defaults of Silero's `get_speech_timestamps`.
const THRESHOLD: f32 = 0.5;
/// Speech only ends below this, so a score wavering around the threshold does not split it.
const END_THRESHOLD: f32 = THRESHOLD - 0.15;
const MIN_SPEECH: usize = 250 * SAMPLE_RATE / 1000;
const MIN_SILENCE: usize = 100 * SAMPLE_RATE / 1000;
const PADDING: usize = 30 * SAMPLE_RATE / 1000;

/// Speech segments in samples: Silero's `get_speech_timestamps` without a longest segment.
/// `samples` is the length of the audio that `scores` covers.
pub(super) fn speech_segments(scores: &[f32], frame: usize, samples: usize) -> Vec<Range<usize>> {
    let mut segments = Vec::new();
    let mut speech_start = None;
    let mut silence_start = None;
    for (index, &score) in scores.iter().enumerate() {
        let at = index * frame;
        if score >= THRESHOLD {
            silence_start = None;
            speech_start.get_or_insert(at);
        } else if score < END_THRESHOLD
            && let Some(start) = speech_start
        {
            let end = *silence_start.get_or_insert(at);
            if at - end < MIN_SILENCE {
                continue;
            }
            if end - start > MIN_SPEECH {
                segments.push(start..end);
            }
            speech_start = None;
            silence_start = None;
        }
    }
    if let Some(start) = speech_start
        && samples.saturating_sub(start) > MIN_SPEECH
    {
        segments.push(start..samples);
    }
    pad(&mut segments, samples);
    segments
}

/// Widens each segment a little, sharing a silence too short for both sides.
fn pad(segments: &mut [Range<usize>], samples: usize) {
    if let Some(first) = segments.first_mut() {
        first.start = first.start.saturating_sub(PADDING);
    }
    for index in 1..segments.len() {
        let silence = segments[index].start - segments[index - 1].end;
        let padding = PADDING.min(silence / 2);
        segments[index - 1].end += padding;
        segments[index].start -= padding;
    }
    if let Some(last) = segments.last_mut() {
        last.end = (last.end + PADDING).min(samples);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: usize = 512;

    /// One score per frame, from `(score, frames)` runs. Returns starts and ends.
    fn segments(runs: &[(f32, usize)]) -> Vec<(usize, usize)> {
        let scores: Vec<f32> = runs
            .iter()
            .flat_map(|&(score, frames)| vec![score; frames])
            .collect();
        speech_segments(&scores, FRAME, scores.len() * FRAME)
            .into_iter()
            .map(|segment| (segment.start, segment.end))
            .collect()
    }

    #[test]
    fn speech_is_padded_on_both_sides() {
        assert_eq!(
            segments(&[(0.0, 10), (1.0, 20), (0.0, 10)]),
            [(10 * FRAME - PADDING, 30 * FRAME + PADDING)]
        );
    }

    #[test]
    fn short_noises_are_not_speech_and_short_silences_do_not_end_it() {
        // 7 frames are 224 ms.
        assert!(segments(&[(0.0, 10), (1.0, 7), (0.0, 10)]).is_empty());
        // 3 frames are 96 ms.
        assert_eq!(
            segments(&[(1.0, 20), (0.0, 3), (1.0, 20)]),
            [(0, 43 * FRAME)]
        );
    }

    #[test]
    fn a_silence_too_short_for_both_paddings_is_shared() {
        // 50 ms of silence cannot give 30 to each side.
        let mut close = vec![0..8000, 8800..16_000];
        pad(&mut close, 16_000);
        assert_eq!(close, [0..8400, 8400..16_000]);
    }

    #[test]
    fn a_wavering_score_does_not_end_the_speech() {
        assert_eq!(
            segments(&[(1.0, 20), (0.4, 20), (1.0, 20)]),
            [(0, 60 * FRAME)]
        );
    }
}
