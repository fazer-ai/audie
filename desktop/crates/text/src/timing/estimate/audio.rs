//! Where the voice is in the audio of a chunk.

use std::ops::Range;

/// Amplitude above which a sample counts as voice.
pub const VOICE_THRESHOLD: f32 = 0.01;

/// How long the voice must last to start or end the audible stretch.
pub const VOICE_SUSTAIN_MS: u32 = 10;

/// Shortest silence inside the audible stretch a pause can land on.
pub const SILENCE_MIN_MS: u32 = 120;

/// The audible stretch of a chunk: from the first to the last run of
/// voice above [`VOICE_THRESHOLD`] that lasts [`VOICE_SUSTAIN_MS`]. None
/// when the audio never holds the voice that long.
pub fn useful_range(samples: &[f32], rate: u32) -> Option<Range<usize>> {
    let block = (rate as usize / 1000).max(1);
    let need = VOICE_SUSTAIN_MS as usize;
    let loud: Vec<bool> = samples
        .chunks(block)
        .map(|b| b.iter().any(|s| s.abs() > VOICE_THRESHOLD))
        .collect();
    let mut first = None;
    let mut run = 0;
    for (i, &l) in loud.iter().enumerate() {
        run = if l { run + 1 } else { 0 };
        if run == need {
            first = Some(i + 1 - need);
            break;
        }
    }
    let first = first?;
    let mut last = first + need;
    run = 0;
    for i in (first..loud.len()).rev() {
        run = if loud[i] { run + 1 } else { 0 };
        if run == need {
            last = i + need;
            break;
        }
    }
    let start = first * block;
    // The exact last sample above the threshold inside the last block.
    let block_end = (last * block).min(samples.len());
    let end = samples[..block_end]
        .iter()
        .rposition(|s| s.abs() > VOICE_THRESHOLD)
        .map_or(block_end, |p| p + 1);
    let start = start
        + samples[start..end]
            .iter()
            .position(|s| s.abs() > VOICE_THRESHOLD)
            .unwrap_or(0);
    Some(start..end)
}

/// The silences of at least [`SILENCE_MIN_MS`] inside `span`: runs of
/// samples none of which passes [`VOICE_THRESHOLD`].
pub fn silences(samples: &[f32], rate: u32, span: Range<usize>) -> Vec<Range<usize>> {
    let need = (SILENCE_MIN_MS as usize * rate as usize / 1000).max(1);
    let end = span.end.min(samples.len());
    let mut out = Vec::new();
    let mut quiet_from: Option<usize> = None;
    let start = span.start.min(end);
    // One more step past the end closes a run that reaches it.
    let quiet_at = samples[start..end]
        .iter()
        .map(|s| s.abs() <= VOICE_THRESHOLD)
        .chain(std::iter::once(false));
    for (i, quiet) in (start..).zip(quiet_at) {
        match (quiet, quiet_from) {
            (true, None) => quiet_from = Some(i),
            (false, Some(from)) => {
                if i - from >= need {
                    out.push(from..i);
                }
                quiet_from = None;
            }
            _ => {}
        }
    }
    out
}
