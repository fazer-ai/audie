//! Pluggable TTS model families.
//!
//! To support a new kind of model, add a module implementing [`ModelFamily`]
//! (Hugging Face repo detection + loading into a [`SpeechEngine`]), add its
//! [`EngineType`] variant, and list it in [`FAMILIES`]. Download, playback,
//! history and the Models UI work unchanged.

pub mod apple_system;
pub mod fazer_hosted;
pub(crate) mod kokoro;
pub mod openai_compatible;
pub mod remote_config;
pub mod retired_models;

use std::path::{Path, PathBuf};

use tts_rs::SynthesisResult;

use crate::managers::model::{
    hf_file_url, size_mb, EngineType, HfSibling, ModelComponent, ModelInfo,
};

/// How the caller steers a streaming synthesis.
pub struct StreamControl<'a> {
    /// False once the synthesis should stop (stop, model switch).
    pub keep_going: &'a dyn Fn() -> bool,
    /// False while the player has no room for more audio: a streaming
    /// engine waits before reading more.
    pub has_room: &'a dyn Fn() -> bool,
}

impl StreamControl<'_> {
    /// Never stops, always has room.
    pub fn unbounded() -> StreamControl<'static> {
        StreamControl {
            keep_going: &|| true,
            has_room: &|| true,
        }
    }
}

/// Request to synthesize one part of a chunk.
#[allow(dead_code)] // Used by the speech highlight packages.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SynthesisRequest<'a> {
    pub text: &'a str,
    pub voice: &'a str,
    /// espeak-ng voice to phonemize `text` in, when it is not the voice's
    /// own language (see [`SpeechEngine::synthesize_in`]).
    pub lang: Option<&'a str>,
    pub speed: f32,
}

/// A word the engine reports, relative to one call.
#[allow(dead_code)] // Used by the speech highlight packages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineWord {
    /// Bytes in [`SynthesisRequest::text`], on character boundaries.
    pub text: std::ops::Range<usize>,
    /// Samples since the first sample this call handed to `on_audio`, at
    /// `sample_rate`.
    pub start: u64,
    /// None when the engine only knows the start (Mac voices): the next
    /// word's start or the end of the audio closes it.
    pub end: Option<u64>,
    pub sample_rate: u32,
}

/// Whether and when an engine reports word timings.
#[allow(dead_code)] // Used by the speech highlight packages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WordTimingSupport {
    /// Never.
    None,
    /// Along with the audio they cover.
    WithAudio,
    /// After the audio (the hosted voice aligns once the speech ends).
    AfterAudio,
}

/// Receives the words an engine reports during
/// [`SpeechEngine::synthesize_timed`].
#[allow(dead_code)]
pub type WordSink<'a> = dyn FnMut(EngineWord) + 'a;

/// What [`SpeechEngine::synthesize_timed`] does for an engine without word
/// timings, as reads have always worked: without `lang`, a streaming
/// synthesis, and with it, [`SpeechEngine::synthesize_in`] handed over at
/// once.
#[allow(dead_code)]
pub fn default_synthesize_timed<E: SpeechEngine + ?Sized>(
    engine: &mut E,
    req: &SynthesisRequest<'_>,
    on_audio: &mut openai_compatible::AudioSink<'_>,
    control: &StreamControl<'_>,
) -> Result<(), String> {
    match req.lang {
        None => engine.synthesize_streaming(req.text, req.voice, req.speed, on_audio, control),
        Some(lang) => {
            let result = engine.synthesize_in(req.text, req.voice, Some(lang), req.speed)?;
            if !result.samples.is_empty() {
                on_audio(result.samples, result.sample_rate);
            }
            Ok(())
        }
    }
}

/// A loaded model that can turn text into audio.
pub trait SpeechEngine: Send {
    fn list_voices(&self) -> Vec<String>;

    /// Voice used for warmup and when the configured voice is unavailable.
    fn default_voice(&self) -> String {
        self.list_voices().into_iter().next().unwrap_or_default()
    }

    fn synthesize(
        &mut self,
        text: &str,
        voice: &str,
        speed: f32,
    ) -> Result<SynthesisResult, String>;

    /// [`SpeechEngine::synthesize`] with `text` phonemized in `lang` (an
    /// espeak-ng voice) instead of the voice's own language, for a voice
    /// reading a passage in another language. Engines that do not phonemize
    /// ignore `lang`.
    fn synthesize_in(
        &mut self,
        text: &str,
        voice: &str,
        lang: Option<&str>,
        speed: f32,
    ) -> Result<SynthesisResult, String> {
        let _ = lang;
        self.synthesize(text, voice, speed)
    }

    /// Synthesizes `text`, handing audio to `on_audio` (mono samples and
    /// their sample rate) as it becomes available. Engines that stream call
    /// it several times, from the first audio on, return promptly once
    /// `control.keep_going` turns false, and wait (without blocking their
    /// deadline) while `control.has_room` is false. The default hands over
    /// the whole result of [`SpeechEngine::synthesize`] at once.
    fn synthesize_streaming(
        &mut self,
        text: &str,
        voice: &str,
        speed: f32,
        on_audio: &mut openai_compatible::AudioSink<'_>,
        _control: &StreamControl<'_>,
    ) -> Result<(), String> {
        let result = self.synthesize(text, voice, speed)?;
        if !result.samples.is_empty() {
            on_audio(result.samples, result.sample_rate);
        }
        Ok(())
    }

    /// Whether [`SpeechEngine::synthesize_streaming`] hands over audio
    /// before the synthesis ends (chunking then favors longer chunks).
    fn streams(&self) -> bool {
        false
    }

    /// Whether [`SpeechEngine::synthesize_timed`] reports word timings,
    /// and when.
    #[allow(dead_code)]
    fn word_timing(&self) -> WordTimingSupport {
        WordTimingSupport::None
    }

    /// Synthesizes like [`SpeechEngine::synthesize_streaming`] (or
    /// [`SpeechEngine::synthesize_in`] with `req.lang`) and reports the
    /// spoken words to `on_word`. An engine that implements it guarantees:
    /// words in increasing order of `text.start`, inside the requested text,
    /// all delivered before the call returns, and times in the domain of
    /// the audio handed to `on_audio` (after speed, time-stretch and the
    /// engine's own crossfades). An engine without timings never calls
    /// `on_word`, which is what the default does.
    #[allow(dead_code)]
    fn synthesize_timed(
        &mut self,
        req: &SynthesisRequest<'_>,
        on_audio: &mut openai_compatible::AudioSink<'_>,
        on_word: &mut WordSink<'_>,
        control: &StreamControl<'_>,
    ) -> Result<(), String> {
        let _ = on_word;
        default_synthesize_timed(self, req, on_audio, control)
    }

    /// Prime the engine after loading. Local engines run a short synthesis so
    /// the first real read is fast.
    fn warmup(&mut self) {
        let voice = self.default_voice();
        let _ = self.synthesize("Hello.", &voice, 1.0);
    }
}

pub struct LoadContext<'a> {
    pub model_dir: &'a Path,
    /// Writable per-model directory for caches (e.g. optimized ONNX graphs).
    pub cache_dir: Option<PathBuf>,
    pub espeak_bin: Option<PathBuf>,
    pub espeak_data: Option<PathBuf>,
    pub num_threads: usize,
}

/// File listing of a Hugging Face model repository.
pub struct HfRepo<'a> {
    pub id: &'a str,
    pub files: &'a [HfSibling],
}

impl HfRepo<'_> {
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.files.iter().map(|f| f.rfilename.as_str())
    }

    pub fn size(&self, path: &str) -> Option<u64> {
        self.files.iter().find(|f| f.rfilename == path)?.size
    }

    /// Model ID prefix unique to this repo.
    pub fn slug(&self) -> String {
        format!("hf-{}", self.id.replace('/', "--"))
    }

    pub fn component(&self, path: &str, filename: String) -> ModelComponent {
        ModelComponent {
            url: hf_file_url(self.id, path),
            filename,
            size_mb: self.size(path).map(size_mb).unwrap_or(0),
            sha256: None,
            replaces: Vec::new(),
        }
    }
}

pub trait ModelFamily: Sync {
    fn engine_type(&self) -> EngineType;

    /// Human-readable file layout, shown when a repo matches no family.
    fn layout(&self) -> &'static str;

    /// Models this family can run from the repo; empty if it doesn't match.
    fn detect(&self, repo: &HfRepo) -> Vec<ModelInfo>;

    fn load(&self, ctx: &LoadContext) -> Result<Box<dyn SpeechEngine>, String>;
}

/// Registered families, in detection priority order.
/// Piper is disabled until it has had more testing.
pub static FAMILIES: &[&dyn ModelFamily] = &[
    &kokoro::Kokoro,
    &openai_compatible::OpenAiCompatible,
    &fazer_hosted::FazerHosted,
    &apple_system::AppleSystem,
];

pub fn family_for(engine_type: &EngineType) -> &'static dyn ModelFamily {
    *FAMILIES
        .iter()
        .find(|f| &f.engine_type() == engine_type)
        .expect("every EngineType has a registered ModelFamily")
}

pub fn detect(repo: &HfRepo) -> anyhow::Result<Vec<ModelInfo>> {
    for family in FAMILIES {
        let models = family.detect(repo);
        if !models.is_empty() {
            return Ok(models);
        }
    }
    let supported: Vec<_> = FAMILIES.iter().map(|f| f.layout()).collect();
    anyhow::bail!(
        "{} has no model fazer.ai reader can run. Supported: {}.",
        repo.id,
        supported.join(" and ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_engine_type_has_a_family() {
        for engine_type in [
            EngineType::Kokoro,
            EngineType::OpenAiCompatible,
            EngineType::FazerAiHosted,
            EngineType::AppleSystem,
        ] {
            assert_eq!(family_for(&engine_type).engine_type(), engine_type);
        }
    }

    /// Records which entry point the default took.
    #[derive(Default)]
    struct Fake {
        calls: Vec<String>,
    }

    impl SpeechEngine for Fake {
        fn list_voices(&self) -> Vec<String> {
            vec!["v".into()]
        }

        fn synthesize(
            &mut self,
            text: &str,
            _voice: &str,
            _speed: f32,
        ) -> Result<SynthesisResult, String> {
            self.calls.push(format!("synthesize {text}"));
            Ok(SynthesisResult {
                samples: vec![0.5; 4],
                sample_rate: 24000,
            })
        }

        fn synthesize_in(
            &mut self,
            text: &str,
            _voice: &str,
            lang: Option<&str>,
            _speed: f32,
        ) -> Result<SynthesisResult, String> {
            self.calls.push(format!("in {text} {lang:?}"));
            Ok(SynthesisResult {
                samples: vec![0.25; 3],
                sample_rate: 22050,
            })
        }

        fn synthesize_streaming(
            &mut self,
            text: &str,
            _voice: &str,
            _speed: f32,
            on_audio: &mut openai_compatible::AudioSink<'_>,
            _control: &StreamControl<'_>,
        ) -> Result<(), String> {
            self.calls.push(format!("streaming {text}"));
            on_audio(vec![0.1; 2], 24000);
            on_audio(vec![0.2; 2], 24000);
            Ok(())
        }
    }

    fn run_timed(engine: &mut Fake, lang: Option<&str>) -> (Vec<(usize, u32)>, usize) {
        let req = SynthesisRequest {
            text: "Olá.",
            voice: "v",
            lang,
            speed: 1.0,
        };
        let mut audio = Vec::new();
        let mut words = 0;
        engine
            .synthesize_timed(
                &req,
                &mut |samples, rate| audio.push((samples.len(), rate)),
                &mut |_| words += 1,
                &StreamControl::unbounded(),
            )
            .unwrap();
        (audio, words)
    }

    #[test]
    fn default_timed_streams_without_lang() {
        let mut engine = Fake::default();
        assert_eq!(engine.word_timing(), WordTimingSupport::None);
        let (audio, words) = run_timed(&mut engine, None);
        assert_eq!(engine.calls, ["streaming Olá."]);
        assert_eq!(audio, [(2, 24000), (2, 24000)]);
        assert_eq!(words, 0);
    }

    #[test]
    fn default_timed_with_lang_hands_over_once() {
        let mut engine = Fake::default();
        let (audio, words) = run_timed(&mut engine, Some("en-us"));
        assert_eq!(engine.calls, ["in Olá. Some(\"en-us\")"]);
        assert_eq!(audio, [(3, 22050)]);
        assert_eq!(words, 0);
    }
}
