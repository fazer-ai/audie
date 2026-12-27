use std::collections::VecDeque;
use std::ops::Range;

use audie_speech::WordMark;
use audie_timeline::Utf16Index;

use crate::feed::Marker;

/// What `AVSpeechSynthesisMarker.byteSampleOffset` counts: bytes of 32-bit float sound in one
/// channel. Apple does not say it. `tests/real_voices.rs` settles it against where each word sounds.
const BYTES_PER_SAMPLE: u64 = 4;

/// Turns the markers of one read into the words of the engine contract.
///
/// A marker only says where a word starts, so the next one ends it, silence in between included, and
/// the end of the sound ends the last. A word goes out once its sound did.
pub(crate) struct WordTimes<'a> {
    text: &'a str,
    index: Utf16Index,
    /// Words not handed over yet, with the sample they start at.
    pending: VecDeque<(Range<usize>, u64)>,
    /// Where the last word taken starts, in the text and in the sound.
    last: Option<(usize, u64)>,
    /// Samples handed over so far.
    delivered: u64,
}

impl<'a> WordTimes<'a> {
    pub(crate) fn new(text: &'a str) -> Self {
        Self {
            text,
            index: Utf16Index::new(text),
            pending: VecDeque::new(),
            last: None,
            delivered: 0,
        }
    }

    pub(crate) fn sound(&mut self, samples: usize) {
        self.delivered += samples as u64;
    }

    /// Takes a marker, unless it holds no word or does not move forward in the text and in time: an
    /// emoji the voice says as several words comes once per word, always with the same range.
    pub(crate) fn marker(&mut self, marker: Marker) {
        let Some(range) = self.word_range(marker) else {
            return;
        };
        let start = marker.byte_offset / BYTES_PER_SAMPLE;
        if self
            .last
            .is_some_and(|(byte, sample)| range.start <= byte || start < sample)
        {
            return;
        }
        self.last = Some((range.start, start));
        self.pending.push_back((range, start));
    }

    /// The next word whose sound was handed over to its end.
    pub(crate) fn ready(&mut self) -> Option<WordMark> {
        let end = self.pending.get(1)?.1;
        if end > self.delivered {
            return None;
        }
        self.pop(end)
    }

    /// The next word left at the end of the sound, which no word goes past.
    pub(crate) fn rest(&mut self) -> Option<WordMark> {
        let end = self.pending.get(1).map_or(self.delivered, |next| next.1);
        self.pop(end.min(self.delivered))
    }

    fn pop(&mut self, end: u64) -> Option<WordMark> {
        let (text, start) = self.pending.pop_front()?;
        Some(WordMark {
            text,
            samples: start.min(end)..end,
        })
    }

    /// The bytes of a marker, without the punctuation the system leaves in it ("Dois."). None when
    /// nothing else is there.
    fn word_range(&self, marker: Marker) -> Option<Range<usize>> {
        let byte = |utf16: usize| self.index.to_byte(u32::try_from(utf16).unwrap_or(u32::MAX));
        let start = byte(marker.start);
        let word = self
            .text
            .get(start..byte(marker.start.saturating_add(marker.len)))?;
        let trimmed = word.trim_start_matches(is_edge_punctuation);
        let start = start + (word.len() - trimmed.len());
        let trimmed = trimmed.trim_end_matches(is_edge_punctuation);
        (!trimmed.is_empty()).then(|| start..start + trimmed.len())
    }
}

fn is_edge_punctuation(c: char) -> bool {
    c.is_whitespace()
        || ".,;:!?…\"'“”‘’«»()[]{}¿¡。、，．！？：；「」『』（）【】《》〈〉·।॥".contains(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A marker at a sample.
    fn marker(start: usize, len: usize, sample: u64) -> Marker {
        Marker {
            start,
            len,
            byte_offset: sample * 4,
        }
    }

    /// The words of a read whose sound came in one piece of `samples`.
    fn words_of<'t>(
        text: &'t str,
        markers: &[Marker],
        samples: usize,
    ) -> Vec<(&'t str, Range<u64>)> {
        let mut times = WordTimes::new(text);
        for marker in markers {
            times.marker(*marker);
        }
        times.sound(samples);
        std::iter::from_fn(|| times.rest())
            .map(|word| (&text[word.text], word.samples))
            .collect()
    }

    fn spoken<'t>(text: &'t str, markers: &[Marker]) -> Vec<&'t str> {
        words_of(text, markers, 1_000_000)
            .into_iter()
            .map(|(word, _)| word)
            .collect()
    }

    #[test]
    fn utf16_ranges_become_bytes_with_accents_and_emoji() {
        // As macOS 27.3 marks it: the punctuation inside the word, and the emoji once per word it
        // is said with.
        let got = words_of(
            "Olá 😀 mundo, ação é já.",
            &[
                marker(0, 3, 0),
                marker(4, 2, 6_160),
                marker(4, 2, 15_620),
                marker(7, 6, 30_140),
                marker(14, 4, 43_120),
                marker(19, 1, 52_360),
                marker(21, 3, 55_000),
            ],
            60_000,
        );
        assert_eq!(
            got,
            [
                ("Olá", 0..6_160),
                ("😀", 6_160..30_140),
                ("mundo", 30_140..43_120),
                ("ação", 43_120..52_360),
                ("é", 52_360..55_000),
                ("já", 55_000..60_000),
            ]
        );
    }

    #[test]
    fn a_block_the_voice_says_as_one_word_stays_whole() {
        let got = spoken(
            "Corre a 10 km/h às 14h30, Dr. Silva.",
            &[
                marker(0, 5, 0),
                marker(6, 1, 5_000),
                marker(8, 7, 8_580),
                marker(16, 2, 57_530),
                marker(19, 5, 61_050),
                // A comma by itself, and a word at the same place in the sound.
                marker(24, 1, 92_510),
                marker(26, 3, 92_510),
                marker(30, 6, 102_410),
            ],
        );
        assert_eq!(got, ["Corre", "a", "10 km/h", "às", "14h30", "Dr", "Silva"]);
    }

    #[test]
    fn quotes_and_brackets_around_a_word_are_left_out() {
        let got = spoken("“Olá” (mundo)", &[marker(0, 5, 0), marker(6, 7, 1_000)]);
        assert_eq!(got, ["Olá", "mundo"]);
    }

    #[test]
    fn punctuation_of_other_scripts_is_left_out() {
        let got = spoken(
            "世界。你好，。नमस्ते।",
            &[
                marker(0, 3, 0),
                marker(3, 3, 1_000),
                marker(6, 1, 2_000),
                marker(7, 7, 3_000),
            ],
        );
        assert_eq!(got, ["世界", "你好", "नमस्ते"]);
    }

    #[test]
    fn a_word_goes_out_once_its_sound_did() {
        let mut times = WordTimes::new("Um. Dois.");
        times.marker(marker(0, 3, 0));
        times.sound(5_000);
        assert_eq!(times.ready(), None, "nothing says where it ends");
        times.marker(marker(4, 5, 10_780));
        assert_eq!(times.ready(), None, "it is still sounding");
        times.sound(5_780);
        let word = |text, samples| Some(WordMark { text, samples });
        assert_eq!(times.ready(), word(0..2, 0..10_780));
        assert_eq!(times.ready(), None);
        times.sound(1_000);
        assert_eq!(times.rest(), word(4..8, 10_780..11_780));
        assert_eq!(times.rest(), None);
    }

    #[test]
    fn markers_out_of_the_text_or_of_the_sound_stay_inside() {
        assert!(spoken("Um.", &[marker(9, 3, 0), marker(2, 1, 0)]).is_empty());
        assert_eq!(spoken("Um.", &[marker(0, usize::MAX, 0)]), ["Um"]);
        assert_eq!(
            words_of("Um. Dois.", &[marker(0, 3, 0), marker(4, 5, 900)], 100),
            [("Um", 0..100), ("Dois", 100..100)]
        );
    }

    #[test]
    fn a_marker_that_goes_back_is_dropped() {
        let got = words_of(
            "Um dois três",
            &[
                marker(3, 4, 500),
                marker(0, 2, 600),
                marker(8, 4, 400),
                marker(8, 4, 700),
            ],
            900,
        );
        assert_eq!(got, [("dois", 500..700), ("três", 700..900)]);
    }
}
