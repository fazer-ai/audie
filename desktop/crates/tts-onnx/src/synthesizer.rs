use std::path::Path;

use audie_speech::{
    Cancel, Flow, Runs, SpeechError, Synthesizer, SynthesizerInfo, TtsRequest, TtsSink, WordMark,
    WordTiming,
};

use crate::Language;
use crate::model::Model;
use crate::network::{Kokoro, Network, OnnxRuntime};
use crate::phonemes::{Phonemes, Style, phonemize};
use crate::phonemizer::Phonemizer;
use crate::rendering::{self, Joiner, RATE, WordTimes};
use crate::voices::Voices;
use audie_stretch::Stretch;

/// Speaks with a [`Model`].
///
/// The words of a passage reach the sink before its sound, since a sink may hold the caller for as
/// long as the sound plays.
pub struct OnnxSynthesizer {
    network: Box<dyn Network>,
    voices: Voices,
    style: Style,
    phonemizer: Box<dyn Phonemizer>,
}

impl OnnxSynthesizer {
    /// Loads `model` from its folder, which takes from a second to several. `threads` is how many
    /// of the CPU the network may use.
    pub fn load(
        runtime: &OnnxRuntime,
        model: Model,
        folder: &Path,
        phonemizer: Box<dyn Phonemizer>,
        threads: usize,
    ) -> Result<Self, SpeechError> {
        // The voices first: they are quick to find missing.
        let voices = Voices::open(model, folder)?;
        let network = Kokoro::load(runtime, &folder.join(model.network_file()), threads)?;
        Ok(Self {
            network: Box::new(network),
            voices,
            style: model.style(),
            phonemizer,
        })
    }
}

impl Synthesizer for OnnxSynthesizer {
    fn info(&self) -> SynthesizerInfo {
        SynthesizerInfo {
            voices: self.voices.info(),
            word_timing: WordTiming::WithAudio,
            runs: Runs::OnDevice,
        }
    }

    fn synthesize(
        &mut self,
        request: &TtsRequest,
        sink: &mut dyn TtsSink,
        cancel: &Cancel,
    ) -> Result<(), SpeechError> {
        let (of_voice, styles) = self.voices.get(&request.voice)?;
        let language = Language::for_request(request.language.as_deref(), of_voice)?;
        let mut stretch = Stretch::new(request.speed, RATE)?;
        let text = request.text.expose();
        let Phonemes { tokens, words } =
            phonemize(text, language, self.style, self.phonemizer.as_mut())?;

        let mut joiner = Joiner::default();
        let mut times = WordTimes::default();
        let mut made = 0;
        let mut rest = &tokens[..];
        for run in rendering::runs(&tokens) {
            if cancel.is_cancelled() {
                return Err(SpeechError::Cancelled);
            }
            rest = &rest[run.len()..];
            let is_last = rest.is_empty();
            let ids: Vec<i64> = run.iter().map(|token| token.id).collect();
            let spoken = self
                .network
                .speak(&ids, styles.for_length(run.len()), cancel)?;

            let (starts, mut sound) = joiner.push(&spoken.audio);
            if is_last {
                sound.extend(joiner.finish());
            }
            let sound = stretch.push(sound, is_last)?;
            made += sound.len() as u64;

            let mut marks = Vec::new();
            for (token, time) in run
                .iter()
                .zip(rendering::phoneme_times(&spoken, run.len()).unwrap_or_default())
            {
                marks.extend(times.push(token, &(starts + time.start..starts + time.end)));
            }
            marks.extend(times.finish(rest.iter().find_map(|token| token.word)));
            // The changed speed is not exact to the sample, and no word goes past the sound.
            let end = if is_last { made } else { u64::MAX };
            for (word, time) in marks {
                let samples = stretch.place(&time);
                sink.word(WordMark {
                    text: words[word].clone(),
                    samples: samples.start.min(end)..samples.end.min(end),
                });
            }
            if !sound.is_empty() && sink.audio(&sound, RATE) == Flow::Stop {
                return Ok(());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
