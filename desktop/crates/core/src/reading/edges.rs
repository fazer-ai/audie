//! The silence between two parts of a sentence, each spoken by another voice.

/// At a junction, at most this much of the silence of each side is kept, in seconds.
const KEPT: f32 = 0.12;
/// Amplitude up to which a sample counts as silence.
const SILENCE: f32 = 0.01;

/// Cuts the silence at the edges of one part while its sound streams. The outer edges of a sentence
/// stay as they are.
pub(super) struct Edges {
    cut_start: bool,
    cut_end: bool,
    /// Silence that is thrown away if the sound ends in it.
    held: Vec<f32>,
    /// Samples cut from the start.
    pub cut: u64,
}

impl Edges {
    pub(super) fn new(follows: bool, is_followed: bool) -> Self {
        Self {
            cut_start: follows,
            cut_end: is_followed,
            held: Vec::new(),
            cut: 0,
        }
    }

    /// What of the sound so far can be played now.
    pub(super) fn push(&mut self, pcm: &[f32], rate: u32) -> Vec<f32> {
        let mut sound = std::mem::take(&mut self.held);
        sound.extend_from_slice(pcm);
        let is_loud = |sample: &f32| sample.abs() > SILENCE;
        if self.cut_start {
            let loud = sound.iter().position(is_loud);
            let cut = loud.unwrap_or(sound.len()).saturating_sub(kept(rate));
            sound.drain(..cut);
            self.cut += cut as u64;
            if loud.is_none() {
                self.held = sound;
                return Vec::new();
            }
            self.cut_start = false;
        }
        if self.cut_end {
            let end = sound.iter().rposition(is_loud).map_or(0, |last| last + 1);
            self.held = sound.split_off(end);
        }
        sound
    }

    /// The silence that stays at the end.
    pub(super) fn finish(&mut self, rate: u32) -> Vec<f32> {
        let mut rest = std::mem::take(&mut self.held);
        rest.truncate(kept(rate));
        rest
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "a rate is a small positive number"
)]
fn kept(rate: u32) -> usize {
    (KEPT * rate as f32) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 1_000;

    /// 500 ms of silence, 300 of sound with a breath in the middle, 500 of silence.
    fn part() -> Vec<f32> {
        [
            vec![0.0; 500],
            vec![0.5; 100],
            vec![0.0; 100],
            vec![0.5; 100],
            vec![0.0; 500],
        ]
        .concat()
    }

    fn run(mut edges: Edges, piece: usize) -> (usize, u64) {
        let mut out = Vec::new();
        for pcm in part().chunks(piece) {
            out.extend(edges.push(pcm, RATE));
        }
        out.extend(edges.finish(RATE));
        (out.len(), edges.cut)
    }

    #[test]
    fn a_junction_keeps_little_silence_whatever_the_size_of_the_pieces() {
        for piece in [7, 90, 5_000] {
            assert_eq!(run(Edges::new(true, true), piece), (540, 380), "{piece}");
        }
    }

    #[test]
    fn the_outer_edges_of_a_sentence_stay() {
        assert_eq!(run(Edges::new(false, true), 90), (920, 0));
        assert_eq!(run(Edges::new(true, false), 90), (920, 380));
    }
}
