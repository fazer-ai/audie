use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

use audie_speech::{Cancel, Flow, SpeechError, TtsSink};

use crate::feed::Piece;
use crate::words::WordTimes;

/// How long to wait for a piece before looking at the cancel again.
const POLL: Duration = Duration::from_millis(50);

/// The longest silence of the system. The first sound comes in well under a second, so this means
/// that the main thread is not running its loop or that the voice is gone.
const STALL: Duration = Duration::from_secs(20);

/// Hands one read to `sink`, until its end, a stop or a stall. `next` waits that long for a piece.
pub(crate) fn deliver(
    mut next: impl FnMut(Duration) -> Result<Piece, RecvTimeoutError>,
    text: &str,
    sink: &mut dyn TtsSink,
    cancel: &Cancel,
) -> Result<(), SpeechError> {
    let mut words = WordTimes::new(text);
    // Counted in waits and not with a clock, so time inside the sink is not a silence of the system.
    let mut quiet = Duration::ZERO;
    loop {
        if cancel.is_cancelled() {
            return Err(SpeechError::Cancelled);
        }
        match next(POLL) {
            Ok(Piece::Sound { pcm, rate }) => {
                if sink.audio(&pcm, rate) == Flow::Stop {
                    return Ok(());
                }
                words.sound(pcm.len());
            }
            Ok(Piece::Words(markers)) => {
                for marker in markers {
                    words.marker(marker);
                }
            }
            Ok(Piece::Done) => {
                while let Some(word) = words.rest() {
                    sink.word(word);
                }
                return Ok(());
            }
            Ok(Piece::UnknownFormat) => {
                return Err(SpeechError::Failed {
                    detail: "the voice made sound in a format the app does not read".into(),
                });
            }
            Err(RecvTimeoutError::Timeout) if quiet < STALL => {
                quiet += POLL;
                continue;
            }
            Err(_) => {
                return Err(SpeechError::EngineStopped {
                    detail: "the Mac voice stopped answering".into(),
                });
            }
        }
        quiet = Duration::ZERO;
        // Cancelled inside the sink: the words of a read that is over stay unsaid.
        if cancel.is_cancelled() {
            continue;
        }
        while let Some(word) = words.ready() {
            sink.word(word);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use audie_speech::WordMark;

    use super::*;
    use crate::feed::Marker;

    const TEXT: &str = "Um. Dois.";
    const RATE: u32 = 22_050;

    #[derive(Default)]
    struct Recorder {
        pieces: Vec<(usize, u32)>,
        words: Vec<WordMark>,
        /// Refuses this piece and the ones after it.
        stop_at: Option<usize>,
        cancel_at: Option<(usize, Cancel)>,
    }

    impl TtsSink for Recorder {
        fn audio(&mut self, pcm: &[f32], rate: u32) -> Flow {
            self.pieces.push((pcm.len(), rate));
            if let Some((_, cancel)) = self
                .cancel_at
                .as_ref()
                .filter(|(at, _)| *at == self.pieces.len())
            {
                cancel.cancel();
            }
            if self.stop_at.is_some_and(|at| self.pieces.len() >= at) {
                Flow::Stop
            } else {
                Flow::Continue
            }
        }

        fn word(&mut self, word: WordMark) {
            self.words.push(word);
        }
    }

    fn sound(samples: usize) -> Piece {
        Piece::Sound {
            pcm: vec![0.1; samples],
            rate: RATE,
        }
    }

    fn word(start: usize, len: usize, sample: u64) -> Piece {
        Piece::Words(vec![Marker {
            start,
            len,
            byte_offset: sample * 4,
        }])
    }

    /// In the order macOS 27.3 sends them: the marker of a word just before its sound.
    fn read() -> Vec<Piece> {
        vec![
            word(0, 3, 0),
            sound(100),
            word(4, 5, 100),
            sound(80),
            sound(20),
            Piece::Done,
        ]
    }

    /// Plays `pieces` and then stays silent. Gives how long the read waited in silence.
    fn run(
        pieces: Vec<Piece>,
        sink: &mut Recorder,
        cancel: &Cancel,
    ) -> (Result<(), SpeechError>, Duration) {
        let mut pieces = VecDeque::from(pieces);
        let mut waited = Duration::ZERO;
        let result = deliver(
            |limit| {
                pieces.pop_front().ok_or_else(|| {
                    waited += limit;
                    RecvTimeoutError::Timeout
                })
            },
            TEXT,
            sink,
            cancel,
        );
        (result, waited)
    }

    #[test]
    fn the_sound_and_the_words_reach_the_sink() {
        let mut sink = Recorder::default();
        assert_eq!(run(read(), &mut sink, &Cancel::new()).0, Ok(()));
        assert_eq!(sink.pieces, [(100, RATE), (80, RATE), (20, RATE)]);
        assert_eq!(
            sink.words,
            [
                WordMark {
                    text: 0..2,
                    samples: 0..100
                },
                WordMark {
                    text: 4..8,
                    samples: 100..200
                },
            ]
        );
    }

    #[test]
    fn a_word_comes_before_the_read_ends() {
        let mut pieces = read();
        pieces.truncate(3);
        pieces.push(Piece::UnknownFormat);
        let mut sink = Recorder::default();
        let (result, _) = run(pieces, &mut sink, &Cancel::new());
        assert!(matches!(result, Err(SpeechError::Failed { .. })));
        assert_eq!(sink.words.len(), 1);
    }

    #[test]
    fn a_sink_that_wants_no_more_ends_the_read_without_an_error() {
        let mut sink = Recorder {
            stop_at: Some(2),
            ..Recorder::default()
        };
        assert_eq!(run(read(), &mut sink, &Cancel::new()).0, Ok(()));
        assert_eq!((sink.pieces.len(), sink.words.len()), (2, 1));
    }

    #[test]
    fn a_cancelled_read_says_so_and_hands_nothing_more_over() {
        let cancel = Cancel::new();
        let mut sink = Recorder {
            cancel_at: Some((2, cancel.clone())),
            ..Recorder::default()
        };
        // Both words are known when the cancel comes, inside the second piece.
        let pieces = vec![
            word(0, 3, 0),
            word(4, 5, 100),
            sound(50),
            sound(100),
            Piece::Done,
        ];
        let (result, _) = run(pieces, &mut sink, &cancel);
        assert_eq!(result, Err(SpeechError::Cancelled));
        assert_eq!((sink.pieces.len(), sink.words.len()), (2, 0));
    }

    #[test]
    fn a_silent_system_is_an_engine_that_stopped() {
        let mut sink = Recorder::default();
        let (result, waited) = run(vec![sound(10)], &mut sink, &Cancel::new());
        assert!(matches!(result, Err(SpeechError::EngineStopped { .. })));
        assert!((STALL..STALL * 2).contains(&waited), "{waited:?}");
    }

    #[test]
    fn a_system_that_answers_now_and_then_did_not_stop() {
        let mut polls = 0;
        let result = deliver(
            |_| {
                polls += 1;
                match polls {
                    1_000 => Ok(Piece::Done),
                    n if n % 300 == 0 => Ok(sound(1)),
                    _ => Err(RecvTimeoutError::Timeout),
                }
            },
            TEXT,
            &mut Recorder::default(),
            &Cancel::new(),
        );
        assert_eq!(result, Ok(()));
    }
}
