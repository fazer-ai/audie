//! The moment of the read being heard, and what is spoken then.

use std::time::{Duration, Instant};

use audie_timeline::{ChunkTimeline, PlaybackState, ReadingProgress, TimedSpan};

/// The clock runs ahead of the last progress event by at most this much: past
/// it, the player has more likely stalled than gone on.
const MAX_EXTRAPOLATION: Duration = Duration::from_millis(250);

/// The playback position, between one progress event and the next.
#[derive(Clone)]
pub(super) struct Clock {
    played: u64,
    rate: u32,
    playing: bool,
    latency: u32,
    at: Instant,
}

impl Clock {
    pub(super) fn new(progress: &ReadingProgress, now: Instant) -> Self {
        Self {
            played: progress.played,
            rate: progress.sample_rate,
            playing: progress.state == PlaybackState::Playing,
            latency: progress.latency_samples,
            at: now,
        }
    }

    /// The sample being heard, counted from the start of the read.
    pub(super) fn position(&self, now: Instant) -> u64 {
        let mut position = self.played;
        if self.playing {
            let ahead = now
                .saturating_duration_since(self.at)
                .min(MAX_EXTRAPOLATION);
            position += (ahead.as_secs_f64() * f64::from(self.rate)) as u64;
        }
        position.saturating_sub(u64::from(self.latency))
    }
}

/// The word spoken at `position`, `None` in a pause between two.
pub(super) fn word_at(chunk: &ChunkTimeline, position: u64) -> Option<&TimedSpan> {
    let index = last_started(&chunk.words, chunk.start, position)?;
    let word = &chunk.words[index];
    // The next word has not started: one with no end lasts until the chunk's.
    let end = word.end.map(|end| chunk.start + end).or(chunk.end);
    end.is_none_or(|end| position < end).then_some(word)
}

/// The sentence spoken at `position`. It lasts until the next one starts: it
/// stays lit in the pause after it.
pub(super) fn sentence_at(chunk: &ChunkTimeline, position: u64) -> Option<&TimedSpan> {
    last_started(&chunk.sentences, chunk.start, position).map(|index| &chunk.sentences[index])
}

/// The last of `spans`, timed from `chunk_start`, that started by `position`.
fn last_started(spans: &[TimedSpan], chunk_start: u64, position: u64) -> Option<usize> {
    spans
        .iter()
        .rposition(|span| chunk_start + span.start <= position)
}

#[cfg(test)]
mod tests {
    use audie_timeline::{Granularity, TimingSource};

    use super::*;

    #[test]
    fn the_clock_runs_ahead_while_playing_up_to_a_limit() {
        let t0 = Instant::now();
        let clock = Clock {
            played: 1000,
            rate: 1000,
            playing: true,
            latency: 100,
            at: t0,
        };
        assert_eq!(clock.position(t0 + Duration::from_millis(100)), 1000);
        assert_eq!(clock.position(t0 + Duration::from_secs(5)), 1150);
        let paused = Clock {
            playing: false,
            ..clock
        };
        assert_eq!(paused.position(t0 + Duration::from_secs(5)), 900);
    }

    fn span(start: u64, end: Option<u64>) -> TimedSpan {
        TimedSpan {
            text_start: 0,
            text_end: 1,
            start,
            end,
            source: TimingSource::Engine,
            granularity: Granularity::Word,
        }
    }

    fn chunk(spans: Vec<TimedSpan>, end: Option<u64>) -> ChunkTimeline {
        ChunkTimeline {
            read_id: 1,
            document_id: 1,
            segment: 0,
            chunk: 0,
            revision: 0,
            sample_rate: 1000,
            start: 1000,
            end,
            text_start: 0,
            text_end: 1,
            sentences: spans.clone(),
            words: spans,
            fallback: None,
        }
    }

    #[test]
    fn a_word_lasts_until_its_end_and_a_sentence_until_the_next() {
        let chunk = chunk(vec![span(0, Some(100)), span(150, Some(200))], None);
        assert!(word_at(&chunk, 1120).is_none());
        assert_eq!(sentence_at(&chunk, 1120).map(|s| s.start), Some(0));
        assert_eq!(sentence_at(&chunk, 1150).map(|s| s.start), Some(150));
        assert!(sentence_at(&chunk, 999).is_none());
    }

    #[test]
    fn a_word_with_no_end_lasts_until_the_next_or_the_end_of_the_chunk() {
        let words = vec![span(0, None), span(150, None)];
        let open = chunk(words.clone(), None);
        assert_eq!(word_at(&open, 1149).map(|w| w.start), Some(0));
        assert_eq!(word_at(&open, 9000).map(|w| w.start), Some(150));
        let closed = chunk(words, Some(1300));
        assert_eq!(word_at(&closed, 1299).map(|w| w.start), Some(150));
        assert!(word_at(&closed, 1300).is_none());
    }
}
