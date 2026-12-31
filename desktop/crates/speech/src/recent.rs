//! The sound of the last texts, for the person who has the same one read again.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::{Cancel, Flow, SpeechError, Synthesizer, TtsRequest, TtsSink, WordMark};

/// 32 MB, close to six minutes of Kokoro.
const MOST_SAMPLES: usize = 8_000_000;

/// The sound is of a text of the person, so it does not stay for long after the last reading.
const KEPT_FOR: Duration = Duration::from_secs(10 * 60);

/// Keeps the sound of whole requests, in memory only, and gives it again to an equal one without
/// the engine. Nothing is locked while a request sounds, so no call waits for one.
pub struct Recent {
    kept: Mutex<Shelf>,
    most_samples: usize,
}

struct Shelf {
    /// The one used last is at the end.
    sounds: VecDeque<Arc<Kept>>,
    last_used: Instant,
}

struct Kept {
    request: TtsRequest,
    pieces: Vec<Piece>,
    samples: usize,
}

enum Piece {
    Sound { pcm: Vec<f32>, rate: u32 },
    Word(WordMark),
}

impl Default for Recent {
    fn default() -> Self {
        Self::with_room_for(MOST_SAMPLES)
    }
}

impl Recent {
    fn with_room_for(most_samples: usize) -> Self {
        Self {
            kept: Mutex::new(Shelf {
                sounds: VecDeque::new(),
                last_used: Instant::now(),
            }),
            most_samples,
        }
    }

    /// As [`Synthesizer::synthesize`] of `engine`, which is left alone when the sound is here.
    pub fn synthesize(
        &self,
        engine: &mut dyn Synthesizer,
        request: &TtsRequest,
        sink: &mut dyn TtsSink,
        cancel: &Cancel,
    ) -> Result<(), SpeechError> {
        let kept = self.shelf().take_down(request);
        if let Some(kept) = kept {
            kept.play(sink, cancel);
            return Ok(());
        }
        let mut recorder = Recorder {
            sink,
            pieces: Vec::new(),
            samples: 0,
            most_samples: self.most_samples,
            is_whole: true,
        };
        engine.synthesize(request, &mut recorder, cancel)?;
        let Recorder {
            pieces,
            samples,
            is_whole,
            ..
        } = recorder;
        if is_whole && samples > 0 && !cancel.is_cancelled() {
            let new = Kept {
                request: request.clone(),
                pieces,
                samples,
            };
            self.shelf().put(new, self.most_samples);
        }
        Ok(())
    }

    pub fn clear(&self) {
        self.shelf().sounds.clear();
    }

    /// Lets go of everything when nothing was read for a while. The owner calls it from a timer.
    pub fn clear_if_idle(&self) {
        let mut shelf = self.shelf();
        if shelf.last_used.elapsed() >= KEPT_FOR {
            shelf.sounds.clear();
        }
    }

    fn shelf(&self) -> MutexGuard<'_, Shelf> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Shelf {
    fn take_down(&mut self, request: &TtsRequest) -> Option<Arc<Kept>> {
        let at = self
            .sounds
            .iter()
            .position(|kept| kept.request == *request)?;
        let kept = self.sounds.remove(at)?;
        self.sounds.push_back(Arc::clone(&kept));
        self.last_used = Instant::now();
        Some(kept)
    }

    fn put(&mut self, new: Kept, most_samples: usize) {
        let mut total = new.samples + self.sounds.iter().map(|kept| kept.samples).sum::<usize>();
        while total > most_samples
            && let Some(oldest) = self.sounds.pop_front()
        {
            total -= oldest.samples;
        }
        self.sounds.push_back(Arc::new(new));
        self.last_used = Instant::now();
    }
}

impl Kept {
    fn play(&self, sink: &mut dyn TtsSink, cancel: &Cancel) {
        for piece in &self.pieces {
            if cancel.is_cancelled() {
                return;
            }
            match piece {
                Piece::Sound { pcm, rate } => {
                    if sink.audio(pcm, *rate) == Flow::Stop {
                        return;
                    }
                }
                Piece::Word(word) => sink.word(word.clone()),
            }
        }
    }
}

/// Passes everything on, and keeps a copy while it fits.
struct Recorder<'a> {
    sink: &'a mut dyn TtsSink,
    pieces: Vec<Piece>,
    samples: usize,
    most_samples: usize,
    is_whole: bool,
}

impl Recorder<'_> {
    fn give_up(&mut self) {
        self.is_whole = false;
        self.pieces = Vec::new();
    }
}

impl TtsSink for Recorder<'_> {
    fn audio(&mut self, pcm: &[f32], rate: u32) -> Flow {
        if self.is_whole {
            self.samples += pcm.len();
            if self.samples > self.most_samples {
                self.give_up();
            } else {
                self.pieces.push(Piece::Sound {
                    pcm: pcm.to_vec(),
                    rate,
                });
            }
        }
        let flow = self.sink.audio(pcm, rate);
        if flow == Flow::Stop {
            self.give_up();
        }
        flow
    }

    fn word(&mut self, word: WordMark) {
        if self.is_whole {
            self.pieces.push(Piece::Word(word.clone()));
        }
        self.sink.word(word);
    }
}

#[cfg(test)]
mod tests {
    use audie_user_text::UserText;

    use super::*;
    use crate::{Runs, Speed, SynthesizerInfo, WordTiming};

    /// Two pieces of two samples and a word between them, and how many times it was asked.
    #[derive(Default)]
    struct Engine {
        asked: usize,
        fails: bool,
    }

    impl Synthesizer for Engine {
        fn info(&self) -> SynthesizerInfo {
            SynthesizerInfo {
                voices: Vec::new(),
                word_timing: WordTiming::WithAudio,
                runs: Runs::OnDevice,
            }
        }

        fn synthesize(
            &mut self,
            _: &TtsRequest,
            sink: &mut dyn TtsSink,
            _: &Cancel,
        ) -> Result<(), SpeechError> {
            self.asked += 1;
            if sink.audio(&[0.1, 0.2], 24_000) == Flow::Stop {
                return Ok(());
            }
            sink.word(WordMark {
                text: 0..3,
                samples: 0..2,
            });
            if self.fails {
                return Err(SpeechError::ModelMissing);
            }
            sink.audio(&[0.3, 0.4], 24_000);
            Ok(())
        }
    }

    #[derive(Debug, PartialEq)]
    enum Got {
        Sound(Vec<f32>, u32),
        Word(WordMark),
    }

    #[derive(Default)]
    struct Ear {
        got: Vec<Got>,
        stops: bool,
    }

    impl TtsSink for Ear {
        fn audio(&mut self, pcm: &[f32], rate: u32) -> Flow {
            self.got.push(Got::Sound(pcm.to_vec(), rate));
            if self.stops {
                Flow::Stop
            } else {
                Flow::Continue
            }
        }

        fn word(&mut self, word: WordMark) {
            self.got.push(Got::Word(word));
        }
    }

    fn request(text: &str) -> TtsRequest {
        TtsRequest {
            text: UserText::new(text),
            voice: "kokoro/pf_dora".to_owned(),
            language: Some("pt-BR".to_owned()),
            speed: Speed::NORMAL,
        }
    }

    fn say(recent: &Recent, engine: &mut Engine, request: &TtsRequest) -> Vec<Got> {
        let mut ear = Ear::default();
        recent
            .synthesize(engine, request, &mut ear, &Cancel::new())
            .unwrap();
        ear.got
    }

    #[test]
    fn the_same_text_sounds_again_with_its_words_and_no_engine() {
        let (recent, mut engine) = (Recent::default(), Engine::default());
        let first = say(&recent, &mut engine, &request("Olá."));
        assert_eq!(first.len(), 3);
        assert_eq!(say(&recent, &mut engine, &request("Olá.")), first);
        assert_eq!(engine.asked, 1);
    }

    #[test]
    fn another_text_voice_language_or_speed_is_made_anew() {
        let (recent, mut engine) = (Recent::default(), Engine::default());
        let first = request("Olá.");
        let others = [
            request("Oi."),
            TtsRequest {
                voice: "kokoro/pm_alex".to_owned(),
                ..first.clone()
            },
            TtsRequest {
                language: None,
                ..first.clone()
            },
            TtsRequest {
                speed: Speed(125),
                ..first.clone()
            },
        ];
        say(&recent, &mut engine, &first);
        for (before, other) in others.iter().enumerate() {
            say(&recent, &mut engine, other);
            assert_eq!(engine.asked, before + 2);
        }
    }

    #[test]
    fn a_sound_cut_short_is_not_kept() {
        let (recent, mut engine) = (Recent::default(), Engine::default());
        let text = request("Olá.");
        let mut stops = Ear {
            stops: true,
            ..Ear::default()
        };
        recent
            .synthesize(&mut engine, &text, &mut stops, &Cancel::new())
            .unwrap();
        let cancel = Cancel::new();
        cancel.cancel();
        recent
            .synthesize(&mut engine, &text, &mut Ear::default(), &cancel)
            .unwrap();
        engine.fails = true;
        let failed = recent.synthesize(&mut engine, &text, &mut Ear::default(), &Cancel::new());
        assert_eq!(failed, Err(SpeechError::ModelMissing));
        engine.fails = false;
        assert_eq!(say(&recent, &mut engine, &text).len(), 3);
        assert_eq!(engine.asked, 4);
    }

    #[test]
    fn a_kept_sound_stops_when_it_is_told_to() {
        let (recent, mut engine) = (Recent::default(), Engine::default());
        let text = request("Olá.");
        say(&recent, &mut engine, &text);
        let mut stops = Ear {
            stops: true,
            ..Ear::default()
        };
        recent
            .synthesize(&mut engine, &text, &mut stops, &Cancel::new())
            .unwrap();
        assert_eq!(stops.got.len(), 1);
        let cancel = Cancel::new();
        cancel.cancel();
        let mut ear = Ear::default();
        recent
            .synthesize(&mut engine, &text, &mut ear, &cancel)
            .unwrap();
        assert_eq!(ear.got, []);
        assert_eq!(engine.asked, 1);
    }

    #[test]
    fn the_text_used_longest_ago_makes_room_and_one_too_long_is_not_kept() {
        // Each text has four samples.
        let (recent, mut engine) = (Recent::with_room_for(8), Engine::default());
        let [a, b, c] = ["a", "b", "c"].map(request);
        for text in [&a, &b, &a, &c] {
            say(&recent, &mut engine, text);
        }
        assert_eq!(engine.asked, 3);
        say(&recent, &mut engine, &a);
        assert_eq!(engine.asked, 3);
        say(&recent, &mut engine, &b);
        assert_eq!(engine.asked, 4);

        let small = Recent::with_room_for(3);
        assert_eq!(say(&small, &mut engine, &a).len(), 3);
        say(&small, &mut engine, &a);
        assert_eq!(engine.asked, 6);
    }

    /// Clears what is kept while it sounds.
    struct Clears<'a>(&'a Recent);

    impl TtsSink for Clears<'_> {
        fn audio(&mut self, _: &[f32], _: u32) -> Flow {
            assert!(self.0.kept.try_lock().is_ok(), "it is locked");
            self.0.clear();
            Flow::Continue
        }

        fn word(&mut self, _: WordMark) {}
    }

    #[test]
    fn nothing_waits_for_a_text_that_sounds() {
        let (recent, mut engine) = (Recent::default(), Engine::default());
        for _ in 0..2 {
            recent
                .synthesize(
                    &mut engine,
                    &request("Olá."),
                    &mut Clears(&recent),
                    &Cancel::new(),
                )
                .unwrap();
        }
        assert_eq!(engine.asked, 1);
    }

    #[test]
    fn nothing_stays_after_a_while_without_reading() {
        let (recent, mut engine) = (Recent::default(), Engine::default());
        say(&recent, &mut engine, &request("Olá."));
        recent.clear_if_idle();
        assert_eq!(recent.shelf().sounds.len(), 1);
        recent.shelf().last_used = Instant::now().checked_sub(KEPT_FOR).unwrap();
        recent.clear_if_idle();
        assert!(recent.shelf().sounds.is_empty());
    }
}
