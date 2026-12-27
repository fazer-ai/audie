//! Sharing a stretch of audio out among words by weight.

use std::ops::Range;

/// Weight of a word and of the pause after it.
pub type Weight = (f32, f32);

/// How far from where the weights put it a pause may move to a silence.
const SILENCE_MAX_SHIFT_MS: u64 = 400;

/// [`SILENCE_MAX_SHIFT_MS`] in samples at `rate`.
pub fn max_shift(rate: u32) -> u64 {
    SILENCE_MAX_SHIFT_MS * u64::from(rate) / 1000
}

/// Total weight of the words with the pauses between them (not the pause
/// after the last word, which has no audio).
pub fn total_weight(weights: &[Weight]) -> f64 {
    let n = weights.len();
    weights
        .iter()
        .enumerate()
        .map(|(i, (w, p))| *w as f64 + if i + 1 < n { *p as f64 } else { 0.0 })
        .sum()
}

/// Shares `span` out among words given as `(weight, pause_after)`: each
/// word gets its weight's share, and the pause after it is a gap before
/// the next. The result is monotonic and covers `span` from the first
/// start to the last end.
pub fn distribute(weights: &[Weight], span: Range<u64>) -> Vec<Range<u64>> {
    let total = total_weight(weights);
    if weights.is_empty() {
        return Vec::new();
    }
    let len = span.end.saturating_sub(span.start) as f64;
    let at = |w: f64| -> u64 {
        if total <= 0.0 {
            span.start
        } else {
            span.start + (len * (w / total)).round() as u64
        }
    };
    let mut out = Vec::with_capacity(weights.len());
    let mut cum = 0.0f64;
    let n = weights.len();
    for (i, (w, p)) in weights.iter().enumerate() {
        let start = at(cum);
        cum += *w as f64;
        let end = if i + 1 == n {
            span.end.max(start)
        } else {
            at(cum)
        };
        out.push(start..end);
        if i + 1 < n {
            cum += *p as f64;
        }
    }
    out
}

/// [`distribute`], with each punctuation pause moved onto the silence of
/// the audio nearest to where the weights put it, within `max_shift`
/// samples. The words between two such silences share the stretch between
/// them. Silences are matched in order, each at most once.
pub fn distribute_fitted(
    weights: &[Weight],
    span: Range<u64>,
    silences: &[Range<u64>],
    max_shift: u64,
) -> Vec<Range<u64>> {
    let plain = distribute(weights, span.clone());
    let total = total_weight(weights);
    if silences.is_empty() || weights.len() < 2 || total <= 0.0 {
        return plain;
    }
    let scale = span.end.saturating_sub(span.start) as f64 / total;
    // Each pause takes its nearest silence. When two pauses want the same
    // silence, or would cross, the closer one keeps it.
    // (last word before the pause, silence index, distance)
    let mut picks: Vec<(usize, usize, f64)> = Vec::new();
    for (i, (w, p)) in weights.iter().enumerate().take(weights.len() - 1) {
        if *p <= 0.0 {
            continue;
        }
        let centre = plain[i].start as f64 + (*w as f64 + *p as f64 / 2.0) * scale;
        let best = silences
            .iter()
            .enumerate()
            .map(|(j, s)| (j, ((s.start + s.end) as f64 / 2.0 - centre).abs()))
            .filter(|&(_, d)| d <= max_shift as f64)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((j, d)) = best else {
            continue;
        };
        let mut keep = true;
        while let Some(&(_, last_j, last_d)) = picks.last() {
            if last_j < j {
                break;
            }
            if d < last_d {
                picks.pop();
            } else {
                keep = false;
                break;
            }
        }
        if keep {
            picks.push((i, j, d));
        }
    }
    let anchors: Vec<(usize, Range<u64>)> = picks
        .into_iter()
        .map(|(i, j, _)| (i, silences[j].clone()))
        .collect();
    if anchors.is_empty() {
        return plain;
    }
    let mut out = Vec::with_capacity(weights.len());
    let mut first_word = 0;
    let mut from = span.start;
    let last = (weights.len() - 1, span.end..span.end);
    for (i, silence) in anchors.into_iter().chain(std::iter::once(last)) {
        let to = silence.start.max(from);
        out.extend(distribute(&weights[first_word..=i], from..to));
        first_word = i + 1;
        from = silence.end.max(to);
    }
    out
}
