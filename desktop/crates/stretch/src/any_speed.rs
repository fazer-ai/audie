use std::ops::RangeInclusive;

use audie_speech::{
    Cancel, Flow, SpeechError, Speed, Synthesizer, SynthesizerInfo, TtsRequest, TtsSink, WordMark,
};

use crate::stretch::{Stretch, place};

/// A voice that reads at any speed. It is asked for the nearest speed it reaches, because its own
/// fast speech is clearer than a stretched one, and only the rest is stretched.
pub struct AtAnySpeed<S> {
    voices: S,
    /// What the voice with this id reaches by itself.
    reach: fn(&str) -> RangeInclusive<Speed>,
}

impl<S: Synthesizer> AtAnySpeed<S> {
    pub fn new(voices: S, reach: fn(&str) -> RangeInclusive<Speed>) -> Self {
        Self { voices, reach }
    }
}

impl<S: Synthesizer> Synthesizer for AtAnySpeed<S> {
    fn info(&self) -> SynthesizerInfo {
        self.voices.info()
    }

    fn prepare(&mut self) -> Result<(), SpeechError> {
        self.voices.prepare()
    }

    fn synthesize(
        &mut self,
        request: &TtsRequest,
        sink: &mut dyn TtsSink,
        cancel: &Cancel,
    ) -> Result<(), SpeechError> {
        let reach = (self.reach)(&request.voice);
        let own = request.speed.clamp(*reach.start(), *reach.end());
        if own == request.speed {
            return self.voices.synthesize(request, sink, cancel);
        }
        let rest = Speed((f32::from(request.speed.0) / own.factor()).round() as u16);
        let request = TtsRequest {
            speed: own,
            ..request.clone()
        };
        let mut stretched = Stretched {
            rest,
            stretch: None,
            sink,
            is_stopped: false,
            failure: None,
        };
        self.voices.synthesize(&request, &mut stretched, cancel)?;
        stretched.finish(cancel)
    }
}

struct Stretched<'a> {
    rest: Speed,
    /// None until the sound says its rate.
    stretch: Option<(Stretch, u32)>,
    sink: &'a mut dyn TtsSink,
    is_stopped: bool,
    failure: Option<SpeechError>,
}

impl Stretched<'_> {
    fn push(&mut self, pcm: Vec<f32>, rate: u32, is_last: bool) -> Result<Flow, SpeechError> {
        let (stretch, rate) = match &mut self.stretch {
            Some((stretch, rate)) => (stretch, *rate),
            empty => {
                let (stretch, rate) = empty.insert((Stretch::new(self.rest, rate)?, rate));
                (stretch, *rate)
            }
        };
        let sound = stretch.push(pcm, is_last)?;
        Ok(if sound.is_empty() {
            Flow::Continue
        } else {
            self.sink.audio(&sound, rate)
        })
    }

    fn finish(mut self, cancel: &Cancel) -> Result<(), SpeechError> {
        if let Some(failure) = self.failure {
            return Err(failure);
        }
        if let Some((_, rate)) = self.stretch
            && !self.is_stopped
            && !cancel.is_cancelled()
        {
            self.push(Vec::new(), rate, true)?;
        }
        Ok(())
    }
}

impl TtsSink for Stretched<'_> {
    fn audio(&mut self, pcm: &[f32], rate: u32) -> Flow {
        let flow = self
            .push(pcm.to_vec(), rate, false)
            .unwrap_or_else(|error| {
                self.failure = Some(error);
                Flow::Stop
            });
        self.is_stopped |= flow == Flow::Stop;
        flow
    }

    fn word(&mut self, word: WordMark) {
        self.sink.word(WordMark {
            samples: place(self.rest, &word.samples),
            ..word
        });
    }
}

#[cfg(test)]
mod tests {
    use audie_speech::{Runs, WordTiming};
    use audie_user_text::UserText;

    use super::*;

    const RATE: u32 = 8_000;

    /// One second of a word at the normal speed, then a second of silence.
    #[derive(Default)]
    struct OneWord {
        asked: Vec<u16>,
    }
    impl Synthesizer for OneWord {
        fn info(&self) -> SynthesizerInfo {
            SynthesizerInfo {
                voices: Vec::new(),
                word_timing: WordTiming::WithAudio,
                runs: Runs::OnDevice,
            }
        }
        fn synthesize(
            &mut self,
            request: &TtsRequest,
            sink: &mut dyn TtsSink,
            _: &Cancel,
        ) -> Result<(), SpeechError> {
            self.asked.push(request.speed.0);
            let word = (RATE as f32 / request.speed.factor()) as usize;
            sink.word(WordMark {
                text: 0..3,
                samples: 0..word as u64,
            });
            let sound = (0..word * 2).map(|i| {
                let wave = (i as f32 * 200.0 * std::f32::consts::TAU / RATE as f32).sin();
                if i < word { wave * 0.5 } else { 0.0 }
            });
            for piece in sound.collect::<Vec<_>>().chunks(500) {
                if sink.audio(piece, RATE) == Flow::Stop {
                    return Ok(());
                }
            }
            Ok(())
        }
    }

    #[derive(Default)]
    struct Heard {
        sound: Vec<f32>,
        words: Vec<WordMark>,
        /// Refuses the sound after this many samples.
        room: Option<usize>,
    }
    impl TtsSink for Heard {
        fn audio(&mut self, pcm: &[f32], rate: u32) -> Flow {
            assert_eq!(rate, RATE);
            self.sound.extend_from_slice(pcm);
            match self.room {
                Some(room) if self.sound.len() >= room => Flow::Stop,
                _ => Flow::Continue,
            }
        }
        fn word(&mut self, word: WordMark) {
            self.words.push(word);
        }
    }

    fn read(speed: u16, mut heard: Heard) -> (Vec<u16>, Heard) {
        let mut voice = AtAnySpeed::new(OneWord::default(), |_| Speed(80)..=Speed(300));
        let request = TtsRequest {
            text: UserText::new("oi."),
            voice: "ana".to_owned(),
            language: None,
            speed: Speed(speed),
        };
        voice
            .synthesize(&request, &mut heard, &Cancel::new())
            .unwrap();
        (voice.voices.asked, heard)
    }

    #[test]
    fn the_voice_does_what_it_can_and_the_rest_is_stretched() {
        for (speed, own) in [(50, 80), (80, 80), (200, 200), (300, 300), (450, 300)] {
            let (asked, heard) = read(speed, Heard::default());
            assert_eq!(asked, [own], "{speed}");
            let word = RATE as f32 / Speed(speed).factor();
            let off = (heard.sound.len() as f32 - word * 2.0).abs();
            assert!(off < RATE as f32 / 10.0, "{speed}: {}", heard.sound.len());
            let end = heard.words[0].samples.end as usize;
            assert!((end as f32 - word).abs() < RATE as f32 / 50.0, "{speed}");
            // The word is heard up to its end, and not after it.
            let loudest = |sound: &[f32]| sound.iter().fold(0.0_f32, |max, s| max.max(s.abs()));
            let around = RATE as usize / 20;
            assert!(loudest(&heard.sound[end - around..end]) > 0.2, "{speed}");
            assert!(loudest(&heard.sound[end + around..]) < 0.01, "{speed}");
        }
    }

    #[test]
    fn nothing_comes_after_the_listener_had_enough() {
        let room = Some(100);
        let (_, heard) = read(
            450,
            Heard {
                room,
                ..Heard::default()
            },
        );
        let (_, whole) = read(450, Heard::default());
        assert!(heard.sound.len() < whole.sound.len() / 2);
    }
}
