use std::path::Path;

use tts_rs::{
    engines::kokoro::{
        model::{KokoroError, SAMPLE_RATE},
        voices, KokoroEngine, KokoroInferenceParams, KokoroModelParams, PhonemeStyle,
    },
    SynthesisEngine, SynthesisResult,
};

use super::{
    default_synthesize_timed, openai_compatible::AudioSink, EngineWord, HfRepo, LoadContext,
    ModelFamily, SpeechEngine, StreamControl, SynthesisRequest, WordSink, WordTimingSupport,
};
use crate::managers::model::{
    downloadable_model, file_name, kokoro_languages, EngineType, ModelInfo,
};

pub struct Kokoro;

/// What a read reports when the espeak-ng the app ships is missing. The
/// frontend shows it in the person's language (`src/lib/ttsErrors.ts`),
/// and the developer hint goes to the log only.
pub const ESPEAK_MISSING_ERROR: &str = "espeak-missing";

/// An engine error as the read reports it. A missing espeak-ng becomes
/// [`ESPEAK_MISSING_ERROR`], with tts-rs's install hint in the log.
fn engine_error(error: &(dyn std::error::Error + 'static)) -> String {
    match error.downcast_ref::<KokoroError>() {
        Some(KokoroError::EspeakNotFound) => {
            log::error!(
                "{error}. The app runs the espeak-ng in its resources \
                 (resources/espeak-ng/espeak-ng), else the one on PATH. In a dev \
                 build, put a binary in src-tauri/resources/espeak-ng/ as the CI \
                 bundle steps do, or install espeak-ng."
            );
            ESPEAK_MISSING_ERROR.to_string()
        }
        _ => error.to_string(),
    }
}

/// A model with its own raw voices (`*.voice`, such as Canora Portuguese)
/// was trained on Kokoro-82M's own phoneme pipeline; the Kokoro archive
/// alone is run as the app always ran it.
fn phoneme_style_for(dir: &Path) -> PhonemeStyle {
    let has_raw_voices = std::fs::read_dir(dir).is_ok_and(|entries| {
        entries
            .flatten()
            .any(|e| e.path().extension().and_then(|x| x.to_str()) == Some(voices::RAW_VOICE_EXT))
    });
    if has_raw_voices {
        PhonemeStyle::Tied
    } else {
        PhonemeStyle::Plain
    }
}

/// The voice for warmup and for a configured voice the model lacks:
/// af_heart where listed, else the first listed voice.
pub(crate) fn default_voice_among(listed: &[String]) -> String {
    if listed.is_empty() || listed.iter().any(|v| v == "af_heart") {
        "af_heart".to_string()
    } else {
        listed[0].clone()
    }
}

impl ModelFamily for Kokoro {
    fn engine_type(&self) -> EngineType {
        EngineType::Kokoro
    }

    fn layout(&self) -> &'static str {
        "Kokoro ONNX models (.onnx + voices*.bin)"
    }

    fn detect(&self, repo: &HfRepo) -> Vec<ModelInfo> {
        let voices = repo.paths().find(|path| {
            let name = file_name(path);
            name.starts_with("voices") && name.ends_with(".bin")
        });
        let onnx = repo
            .paths()
            .filter(|path| path.ends_with(".onnx"))
            .min_by_key(|path| repo.size(path).unwrap_or(u64::MAX));
        let (Some(onnx), Some(voices)) = (onnx, voices) else {
            return Vec::new();
        };
        vec![downloadable_model(
            repo.slug(),
            repo.id.rsplit('/').next().unwrap_or(repo.id).to_string(),
            format!("Kokoro model from {}", repo.id),
            EngineType::Kokoro,
            kokoro_languages(),
            vec![
                repo.component(onnx, file_name(onnx)),
                repo.component(voices, "voices-v1.0.bin".to_string()),
            ],
            (0.8, 0.85),
            false,
        )]
    }

    fn load(&self, ctx: &LoadContext) -> Result<Box<dyn SpeechEngine>, String> {
        let mut engine = KokoroEngine::with_espeak(ctx.espeak_bin.clone(), ctx.espeak_data.clone());
        engine
            .load_model_with_params(
                ctx.model_dir,
                KokoroModelParams {
                    num_threads: Some(ctx.num_threads),
                    optimized_model_cache_dir: ctx.cache_dir.clone(),
                    phoneme_style: phoneme_style_for(ctx.model_dir),
                },
            )
            .map_err(|e| engine_error(e.as_ref()))?;
        // A newer model file loaded: the older files it replaces go. When
        // it failed and an older one loaded instead, nothing goes.
        if let Some(name) = engine
            .model_file()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
        {
            crate::managers::model::finish_replacement(ctx.model_dir, name);
        }
        Ok(Box::new(engine))
    }
}

impl SpeechEngine for KokoroEngine {
    fn list_voices(&self) -> Vec<String> {
        KokoroEngine::list_voices(self)
            .into_iter()
            .map(String::from)
            .collect()
    }

    fn default_voice(&self) -> String {
        default_voice_among(&SpeechEngine::list_voices(self))
    }

    fn synthesize(
        &mut self,
        text: &str,
        voice: &str,
        speed: f32,
    ) -> Result<SynthesisResult, String> {
        self.synthesize_in(text, voice, None, speed)
    }

    fn synthesize_in(
        &mut self,
        text: &str,
        voice: &str,
        lang: Option<&str>,
        speed: f32,
    ) -> Result<SynthesisResult, String> {
        SynthesisEngine::synthesize(
            self,
            text,
            Some(KokoroInferenceParams {
                voice: voice.to_string(),
                speed,
                lang: lang.map(str::to_string),
            }),
        )
        .map_err(|e| engine_error(e.as_ref()))
    }

    /// With the durations output (Kokoro-82M v1.0, Canora), the words come
    /// with the audio. An older model file still on disk has none.
    fn word_timing(&self) -> WordTimingSupport {
        if self.reports_word_timings() {
            WordTimingSupport::WithAudio
        } else {
            WordTimingSupport::None
        }
    }

    /// The whole audio, then its words.
    fn synthesize_timed(
        &mut self,
        req: &SynthesisRequest<'_>,
        on_audio: &mut AudioSink<'_>,
        on_word: &mut WordSink<'_>,
        control: &StreamControl<'_>,
    ) -> Result<(), String> {
        if !self.reports_word_timings() {
            return default_synthesize_timed(self, req, on_audio, control);
        }
        let (samples, words) = self
            .synthesize_text_timed(
                req.text,
                Some(KokoroInferenceParams {
                    voice: req.voice.to_string(),
                    speed: req.speed,
                    lang: req.lang.map(str::to_string),
                }),
            )
            .map_err(|e| engine_error(&e))?;
        if !samples.is_empty() {
            on_audio(samples, SAMPLE_RATE);
        }
        for word in words {
            on_word(EngineWord {
                text: word.text,
                start: word.start,
                end: Some(word.end),
                sample_rate: SAMPLE_RATE,
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        LoadContext, ModelFamily, SpeechEngine, StreamControl, SynthesisRequest, WordTimingSupport,
    };
    use super::Kokoro;

    #[test]
    fn a_missing_espeak_ng_reaches_the_read_as_its_marker() {
        use super::{engine_error, KokoroError, ESPEAK_MISSING_ERROR};
        let boxed: Box<dyn std::error::Error> = Box::new(KokoroError::EspeakNotFound);
        assert_eq!(engine_error(boxed.as_ref()), ESPEAK_MISSING_ERROR);
        assert_eq!(
            engine_error(&KokoroError::EspeakNotFound),
            ESPEAK_MISSING_ERROR
        );
        // Other errors keep their own text.
        let other = KokoroError::VoiceNotFound("xx".into());
        assert_eq!(engine_error(&other), other.to_string());
    }

    /// An engine with no model loaded (or an older model file, see the
    /// test below) reports no word timings.
    #[test]
    fn without_durations_there_are_no_word_timings() {
        let engine = tts_rs::engines::kokoro::KokoroEngine::new();
        assert_eq!(engine.word_timing(), WordTimingSupport::None);
    }

    /// Through the app's engine trait with the real models: the whole audio
    /// once, then the words, in order, inside the text and the audio. The
    /// legacy 8-bit Kokoro reports none and reads as before. Run with
    /// `KOKORO_DIR` (kokoro-v1.0.fp16.onnx and voices-v1.0.bin),
    /// `CANORA_DIR` (Canora as the app downloads it), optionally
    /// `KOKORO_LEGACY_DIR` (kokoro-quant-convinteger.onnx and
    /// voices-v1.0.bin), and ESPEAK_NG_BIN / ESPEAK_NG_DATA. Point them at
    /// copies: a load removes the files a loaded newer model replaces.
    #[test]
    #[ignore = "needs the Kokoro and Canora models and espeak-ng"]
    fn kokoro_and_canora_report_their_words() {
        let env = |k: &str| std::env::var(k).ok();
        let cases = [
            (
                "KOKORO_DIR",
                "af_heart",
                None,
                "In 2026, Dr. Smith paid $3.50 for a coffee.",
                true,
            ),
            (
                "KOKORO_DIR",
                "af_heart",
                Some("pt-br"),
                "Ela mora em São Paulo.",
                true,
            ),
            (
                "CANORA_DIR",
                "pf_beatriz",
                None,
                "O pai dele mora em São Paulo, e trabalha no centro.",
                true,
            ),
            ("KOKORO_LEGACY_DIR", "af_heart", None, "Hello there.", false),
        ];
        for (var, voice, lang, text, timed) in cases {
            let Some(dir) = env(var) else {
                assert_ne!(var, "KOKORO_DIR", "set KOKORO_DIR");
                continue;
            };
            let dir = std::path::PathBuf::from(dir);
            let ctx = LoadContext {
                model_dir: &dir,
                cache_dir: None,
                espeak_bin: env("ESPEAK_NG_BIN").map(Into::into),
                espeak_data: env("ESPEAK_NG_DATA").map(Into::into),
                num_threads: 4,
            };
            let mut engine = Kokoro.load(&ctx).unwrap();
            let expected = if timed {
                WordTimingSupport::WithAudio
            } else {
                WordTimingSupport::None
            };
            assert_eq!(engine.word_timing(), expected, "{var}");
            let mut audio_calls = Vec::new();
            let mut words = Vec::new();
            let mut audio_len_at_first_word = None;
            engine
                .synthesize_timed(
                    &SynthesisRequest {
                        text,
                        voice,
                        lang,
                        speed: 1.25,
                    },
                    &mut |samples, rate| audio_calls.push((samples.len(), rate)),
                    &mut |w| {
                        audio_len_at_first_word.get_or_insert(words.len());
                        words.push(w)
                    },
                    &StreamControl::unbounded(),
                )
                .unwrap();
            assert_eq!(audio_calls.len(), 1, "{var}");
            let (len, rate) = audio_calls[0];
            assert_eq!(rate, 24_000);
            if !timed {
                assert!(words.is_empty());
                continue;
            }
            assert!(words.len() >= 4, "{var}: {words:?}");
            for pair in words.windows(2) {
                assert!(pair[0].text.end <= pair[1].text.start, "{words:?}");
                assert!(pair[0].start <= pair[1].start, "{words:?}");
            }
            for w in &words {
                assert_eq!(w.sample_rate, 24_000);
                assert!(w.end.unwrap() <= len as u64 && w.start <= w.end.unwrap());
                assert!(text.is_char_boundary(w.text.start) && text.is_char_boundary(w.text.end));
            }
            let spoken: Vec<&str> = words.iter().map(|w| &text[w.text.clone()]).collect();
            println!("{var} {voice} {lang:?}: {spoken:?}");
        }
    }

    /// Warmup and a missing configured voice use af_heart where the model
    /// lists it, else its first voice (Canora lists only its own).
    #[test]
    fn the_default_voice_is_one_the_model_lists() {
        use super::default_voice_among;
        let kokoro: Vec<String> = ["af_alloy", "af_heart", "pf_dora"]
            .map(String::from)
            .to_vec();
        assert_eq!(default_voice_among(&kokoro), "af_heart");
        let canora: Vec<String> = ["pf_beatriz", "pm_rafael"].map(String::from).to_vec();
        assert_eq!(default_voice_among(&canora), "pf_beatriz");
        assert_eq!(default_voice_among(&[]), "af_heart");
    }
}
