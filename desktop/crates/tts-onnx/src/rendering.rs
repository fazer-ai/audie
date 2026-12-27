//! From what the network makes of each run of phonemes to one sound, and where each phoneme is in
//! it, at the normal speed.

use std::ops::Range;

use crate::network::Spoken;
use crate::phonemes::Token;

/// The sample rate of the network.
pub(crate) const RATE: u32 = 24_000;

/// Most phonemes the network takes at once.
pub(crate) const MOST_PHONEMES: usize = 510;

/// Samples in one frame, the unit of the durations.
const FRAME: f64 = 600.0;

/// Samples over which two runs are joined: 10 ms.
const JOIN: usize = 240;

/// Cuts `tokens` in runs the network can take, after punctuation when there is any.
pub(crate) fn runs(mut tokens: &[Token]) -> Vec<&[Token]> {
    let mut runs = Vec::new();
    while tokens.len() > MOST_PHONEMES {
        let pauses = |token: &Token| Token::PAUSES.contains(&token.id);
        let pause = tokens[..MOST_PHONEMES].iter().rposition(pauses);
        let (run, rest) = tokens.split_at(pause.map_or(MOST_PHONEMES, |at| at + 1));
        runs.push(run);
        tokens = rest;
    }
    if !tokens.is_empty() {
        runs.push(tokens);
    }
    runs
}

/// Where each of `count` phonemes sounds in the audio of its run. None when the durations make no
/// sense, and then the words of the run have no time.
pub(crate) fn phoneme_times(spoken: &Spoken, count: usize) -> Option<Vec<Range<u64>>> {
    let frames = &spoken.frames;
    let total: i64 = frames.iter().sum();
    if frames.len() != count + 2 || total <= 0 || frames.iter().any(|frame| *frame < 0) {
        tracing::warn!(
            durations = frames.len(),
            phonemes = count,
            "durations that do not match the phonemes"
        );
        return None;
    }
    let length = spoken.audio.len() as f64;
    let total = total as f64 * FRAME;
    // They add up to the audio in both models. If a model drifts, the words still span it all.
    let scale = if (total - length).abs() > length * 0.02 {
        length / total
    } else {
        1.0
    };
    let at = |frames: i64| ((frames as f64 * FRAME * scale).round().min(length)) as u64;
    let mut elapsed = frames[0];
    let times = frames[1..=count].iter().map(|lasts| {
        let start = at(elapsed);
        elapsed += lasts;
        start..at(elapsed)
    });
    Some(times.collect())
}

/// Joins the audio of the runs with a short crossfade, handing over all but the end that the next
/// run fades into.
#[derive(Debug, Default)]
pub(crate) struct Joiner {
    handed_over: u64,
    end: Vec<f32>,
}

impl Joiner {
    /// Adds a run. Gives where it starts in the whole audio and the audio that is ready.
    pub(crate) fn push(&mut self, audio: &[f32]) -> (u64, Vec<f32>) {
        let overlap = self.end.len().min(audio.len());
        let fade_from = self.end.len() - overlap;
        let starts = self.handed_over + fade_from as u64;
        let mut ready = std::mem::take(&mut self.end);
        for (at, (old, new)) in ready[fade_from..].iter_mut().zip(audio).enumerate() {
            let share = (at + 1) as f32 / (overlap + 1) as f32;
            *old = *old * (1.0 - share) + new * share;
        }
        ready.extend_from_slice(&audio[overlap..]);
        self.end = ready.split_off(ready.len().saturating_sub(JOIN));
        self.handed_over += ready.len() as u64;
        (starts, ready)
    }

    /// The end held back.
    pub(crate) fn finish(&mut self) -> Vec<f32> {
        self.handed_over += self.end.len() as u64;
        std::mem::take(&mut self.end)
    }
}

/// Gathers the times of the phonemes into words.
#[derive(Debug, Default)]
pub(crate) struct WordTimes {
    /// The word being spoken and its time so far.
    open: Option<(usize, Range<u64>)>,
}

impl WordTimes {
    /// Adds a phoneme that sounds during `time`. Gives the word before it, when that one is over.
    pub(crate) fn push(&mut self, token: &Token, time: &Range<u64>) -> Option<(usize, Range<u64>)> {
        let word = token.word?;
        match &mut self.open {
            // A word may go on in the next run.
            Some((open, so_far)) if *open == word => {
                so_far.end = so_far.end.max(time.end);
                None
            }
            open => open.replace((word, time.clone())),
        }
    }

    /// The word being spoken at the end of a run, unless the next phonemes are of the same `next`.
    pub(crate) fn finish(&mut self, next: Option<usize>) -> Option<(usize, Range<u64>)> {
        self.open.take_if(|(word, _)| Some(*word) != next)
    }
}

#[cfg(test)]
mod tests;
