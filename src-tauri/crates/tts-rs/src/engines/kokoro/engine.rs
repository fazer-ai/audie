use std::path::{Path, PathBuf};

use crate::{SynthesisEngine, SynthesisResult};

use super::model::{KokoroError, KokoroModel, WordSamples, SAMPLE_RATE};
use super::phonemizer::{EspeakConfig, PhonemeStyle};

/// Parameters for configuring Kokoro model loading.
#[derive(Debug, Clone, Default)]
pub struct KokoroModelParams {
    /// Number of CPU threads to use for inference.
    /// `None` uses the ORT default (typically all available cores).
    pub num_threads: Option<usize>,
    /// Directory for caching the Level3-optimized ONNX graph, as
    /// `<model>-optimized.onnx` with a stamp of its source.
    ///
    /// - First load: ORT runs Level3 optimization and serialises the result here.
    /// - Subsequent loads of the same model file: the pre-built graph is loaded
    ///   at `Disable` optimization, skipping the 5 to 10 s re-optimization step.
    /// - Caches of any other model file in the directory are deleted.
    ///
    /// Always use a writable location (e.g. app data dir); bundled resource
    /// directories may be read-only.
    pub optimized_model_cache_dir: Option<PathBuf>,
    /// How espeak-ng's IPA becomes the model's phonemes: plain for
    /// Kokoro-82M as the app always ran it, tied for models trained on
    /// Kokoro's own pipeline (misaki), such as Canora Portuguese. English
    /// follows misaki's espeak rules in either style.
    pub phoneme_style: PhonemeStyle,
}

/// Parameters for configuring a Kokoro synthesis request.
#[derive(Debug, Clone)]
pub struct KokoroInferenceParams {
    /// Voice name (e.g. `"af_heart"`, `"bf_emma"`, `"jf_alpha"`).
    pub voice: String,
    /// Speech speed multiplier. Range: 0.5–2.0, default 1.0. Kokoro always
    /// renders at 1.0 and the audio is time-stretched to this speed, because
    /// Kokoro's own speed control distorts phoneme timing.
    pub speed: f32,
    /// espeak-ng language to phonemize in. `None` = the voice's language.
    pub lang: Option<String>,
}

impl Default for KokoroInferenceParams {
    fn default() -> Self {
        Self {
            voice: "af_heart".to_string(),
            speed: 1.0,
            lang: None,
        }
    }
}

/// Kokoro text-to-speech engine.
///
/// Uses the Kokoro-82M ONNX model for high-quality, fast TTS with support
/// for 9 languages. Requires espeak-ng for phonemization.
///
/// # Quick Start
///
/// ```rust,no_run
/// use tts_rs::{SynthesisEngine, engines::kokoro::KokoroEngine};
/// use std::path::PathBuf;
///
/// // Uses system espeak-ng from PATH
/// let mut engine = KokoroEngine::new();
/// engine.load_model(&PathBuf::from("models/kokoro"))?;
/// let result = engine.synthesize("Hello, world!", None)?;
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Bundled espeak-ng
///
/// ```rust,no_run
/// use tts_rs::engines::kokoro::KokoroEngine;
/// use std::path::PathBuf;
///
/// // Point to a bundled espeak-ng binary and data directory
/// let engine = KokoroEngine::with_espeak(
///     Some(PathBuf::from("/app/resources/espeak-ng/espeak-ng")),
///     Some(PathBuf::from("/app/resources/espeak-ng-data")),
/// );
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub struct KokoroEngine {
    model: Option<KokoroModel>,
    model_path: Option<PathBuf>,
    espeak: EspeakConfig,
}

impl Default for KokoroEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl KokoroEngine {
    /// Create a new engine that uses `espeak-ng` from PATH.
    pub fn new() -> Self {
        Self {
            model: None,
            model_path: None,
            espeak: EspeakConfig::default(),
        }
    }

    /// Create a new engine with explicit espeak-ng binary and data paths.
    ///
    /// Use this when bundling espeak-ng with your application. Either path
    /// can be `None` to fall back to the system default.
    pub fn with_espeak(bin_path: Option<PathBuf>, data_path: Option<PathBuf>) -> Self {
        Self {
            model: None,
            model_path: None,
            espeak: EspeakConfig {
                bin_path,
                data_path,
            },
        }
    }

    /// Whether the loaded model has a style named `voice`, including styles
    /// it only borrows (not listed).
    pub fn has_voice(&self, voice: &str) -> bool {
        self.model.as_ref().is_some_and(|m| m.has_voice(voice))
    }

    /// The `.onnx` file the loaded model came from: the preferred one, or
    /// the next when the preferred one failed to load.
    pub fn model_file(&self) -> Option<&Path> {
        self.model.as_ref().map(|m| m.onnx_path())
    }

    /// Whether the loaded model reports phoneme durations, so that
    /// [`Self::synthesize_text_timed`] gives the time of each word. An
    /// older model file (the 8-bit Kokoro export) does not.
    pub fn reports_word_timings(&self) -> bool {
        self.model.as_ref().is_some_and(|m| m.has_durations())
    }

    /// Synthesizes like [`SynthesisEngine::synthesize`] and gives the time
    /// of each word of `text` in the audio returned, at [`SAMPLE_RATE`]:
    /// after the time-stretch to `params.speed`, scaled by the real ratio
    /// of the lengths. Without durations in the model, no words.
    pub fn synthesize_text_timed(
        &mut self,
        text: &str,
        params: Option<KokoroInferenceParams>,
    ) -> Result<(Vec<f32>, Vec<WordSamples>), KokoroError> {
        let model = self.model.as_mut().ok_or(KokoroError::ModelNotLoaded)?;
        let p = params.unwrap_or_else(|| default_params(model));
        let (samples, words) =
            model.synthesize_text_timed(text, &p.voice, 1.0, &self.espeak, p.lang.as_deref())?;
        let rendered = samples.len();
        let samples = apply_speed(samples, p.speed)?;
        let words = stretch_words(words, rendered, samples.len());
        Ok((samples, words))
    }

    /// List all available voice names (requires model to be loaded).
    pub fn list_voices(&self) -> Vec<&str> {
        self.model
            .as_ref()
            .map(|m| m.list_voices())
            .unwrap_or_default()
    }
}

impl Drop for KokoroEngine {
    fn drop(&mut self) {
        self.unload_model();
    }
}

impl SynthesisEngine for KokoroEngine {
    type SynthesisParams = KokoroInferenceParams;
    type ModelParams = KokoroModelParams;

    fn load_model_with_params(
        &mut self,
        model_path: &Path,
        params: Self::ModelParams,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let model = KokoroModel::load(
            model_path,
            params.num_threads,
            params.optimized_model_cache_dir.as_deref(),
            params.phoneme_style,
        )?;
        self.model = Some(model);
        self.model_path = Some(model_path.to_path_buf());
        Ok(())
    }

    fn unload_model(&mut self) {
        self.model = None;
        self.model_path = None;
    }

    fn synthesize(
        &mut self,
        text: &str,
        params: Option<Self::SynthesisParams>,
    ) -> Result<SynthesisResult, Box<dyn std::error::Error>> {
        let model = self.model.as_mut().ok_or(KokoroError::ModelNotLoaded)?;

        let p = params.unwrap_or_else(|| default_params(model));
        let samples =
            model.synthesize_text(text, &p.voice, 1.0, &self.espeak, p.lang.as_deref())?;
        let samples = apply_speed(samples, p.speed)?;

        Ok(SynthesisResult {
            samples,
            sample_rate: SAMPLE_RATE,
        })
    }
}

/// Without params: af_heart where the model lists it, else its first
/// listed voice (a model with its own voices only borrows af_heart).
fn default_params(model: &KokoroModel) -> KokoroInferenceParams {
    let mut p = KokoroInferenceParams::default();
    let listed = model.list_voices();
    if !listed.contains(&p.voice.as_str()) {
        if let Some(first) = listed.first() {
            p.voice = first.to_string();
        }
    }
    p
}

/// Word times of audio `rendered` samples long, moved to the same audio
/// stretched to `stretched` samples: multiplied by the real ratio of the
/// lengths, not by the nominal speed.
fn stretch_words(words: Vec<WordSamples>, rendered: usize, stretched: usize) -> Vec<WordSamples> {
    if rendered == stretched || rendered == 0 {
        return words;
    }
    let ratio = stretched as f64 / rendered as f64;
    let at = |t: u64| ((t as f64 * ratio).round() as u64).min(stretched as u64);
    words
        .into_iter()
        .map(|w| WordSamples {
            start: at(w.start),
            end: at(w.end),
            ..w
        })
        .collect()
}

/// Kokoro's audio at `speed`: unchanged at 1.0, else time-stretched. A
/// speed that is not finite or falls outside the range the stretcher honors
/// is an error, since zero would ask for an output of infinite length.
fn apply_speed(samples: Vec<f32>, speed: f32) -> Result<Vec<f32>, KokoroError> {
    if !speed.is_finite() || !(wsola::MIN_TEMPO..=wsola::MAX_TEMPO).contains(&speed) {
        return Err(KokoroError::InvalidSpeed(speed));
    }
    if speed == 1.0 {
        return Ok(samples);
    }
    Ok(time_stretch(samples, speed)?)
}

/// Change the tempo of mono audio by `tempo` without changing its pitch (WSOLA).
/// Audio too short for one analysis frame is returned unchanged.
fn time_stretch(samples: Vec<f32>, tempo: f32) -> Result<Vec<f32>, wsola::Error> {
    let mut stretcher = wsola::TimeStretch::new(
        std::num::NonZeroU32::new(SAMPLE_RATE).expect("sample rate is non-zero"),
        std::num::NonZeroU16::MIN,
    )?;
    stretcher.set_tempo(tempo);
    stretcher.push(&samples);
    stretcher.set_draining();
    let mut out = Vec::with_capacity((samples.len() as f32 / tempo) as usize);
    let mut buf = vec![0.0; stretcher.min_output_buff_size()];
    loop {
        match stretcher.pull(&mut buf) {
            Ok(0) | Err(wsola::Error::NotEnoughInput) => break,
            Ok(n) => out.extend_from_slice(&buf[..n]),
            Err(e) => return Err(e),
        }
    }
    Ok(if out.is_empty() { samples } else { out })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(seconds: f32) -> Vec<f32> {
        let len = (SAMPLE_RATE as f32 * seconds) as usize;
        (0..len)
            .map(|i| (i as f32 * 220.0 * std::f32::consts::TAU / SAMPLE_RATE as f32).sin())
            .collect()
    }

    fn stretched_seconds(input_seconds: f32, tempo: f32) -> f32 {
        let out = time_stretch(sine(input_seconds), tempo).unwrap();
        out.len() as f32 / SAMPLE_RATE as f32
    }

    /// The stretched length is the original length divided by the speed,
    /// within 2% (WSOLA lands on frame boundaries, not on exact samples).
    #[test]
    fn time_stretch_divides_the_duration_by_the_speed() {
        for tempo in [0.5, 0.8, 1.25, 1.5, 2.0] {
            let expected = 2.0 / tempo;
            let got = stretched_seconds(2.0, tempo);
            assert!(
                (got - expected).abs() <= expected * 0.02,
                "speed {tempo}: expected {expected}s, got {got}s"
            );
        }
    }

    /// Speed 1.0 never reaches the stretcher, so Kokoro's audio comes out
    /// sample for sample as the model rendered it.
    #[test]
    fn speed_one_leaves_the_audio_untouched() {
        let input = sine(1.0);
        let out = apply_speed(input.clone(), 1.0).unwrap();
        assert_eq!(out, input);
    }

    /// A speed of zero, a negative one, one past the stretcher's range or
    /// one that is not finite (a corrupt setting, a caller of the public API)
    /// is refused with an error instead of panicking on the output buffer.
    #[test]
    fn invalid_speed_is_an_error() {
        for speed in [
            0.0,
            -0.0,
            -1.0,
            0.1,
            5.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            let err = apply_speed(sine(0.5), speed).unwrap_err();
            assert!(
                matches!(err, KokoroError::InvalidSpeed(_)),
                "speed {speed}: {err}"
            );
        }
    }

    #[test]
    fn speeds_at_the_edges_of_the_range_are_stretched() {
        for speed in [wsola::MIN_TEMPO, wsola::MAX_TEMPO] {
            let out = apply_speed(sine(1.0), speed).unwrap();
            assert!(!out.is_empty(), "speed {speed}");
        }
    }

    /// Bursts of a tone between silences, as words would be: the audio and
    /// the samples of each burst.
    fn bursts() -> (Vec<f32>, Vec<WordSamples>) {
        let rate = SAMPLE_RATE as usize;
        let mut audio = vec![0.0; rate * 3];
        let mut words = Vec::new();
        for (i, start_ms) in [300usize, 700, 1150, 1500, 2050, 2400].iter().enumerate() {
            let start = start_ms * rate / 1000;
            let len = (120 + 40 * (i % 3)) * rate / 1000;
            for (k, x) in audio[start..start + len].iter_mut().enumerate() {
                *x = 0.5 * (k as f32 * 220.0 * std::f32::consts::TAU / SAMPLE_RATE as f32).sin();
            }
            words.push(WordSamples {
                text: i..i + 1,
                start: start as u64,
                end: (start + len) as u64,
            });
        }
        (audio, words)
    }

    /// Where each burst starts in `audio`: the first sample above half the
    /// tone's amplitude after the silence that follows the previous one.
    fn onsets(audio: &[f32], count: usize) -> Vec<usize> {
        let mut found = Vec::new();
        let mut i = 0;
        while found.len() < count && i < audio.len() {
            if audio[i].abs() > 0.25 {
                found.push(i);
                // Skip to the next silence of 50 ms.
                let mut quiet = 0;
                while i < audio.len() && quiet < SAMPLE_RATE as usize / 20 {
                    quiet = if audio[i].abs() < 0.01 { quiet + 1 } else { 0 };
                    i += 1;
                }
            }
            i += 1;
        }
        found
    }

    /// Word times scaled by the real ratio of the lengths land on the words
    /// of the stretched audio, within 2% of its length.
    #[test]
    fn word_times_follow_the_time_stretch() {
        let (audio, words) = bursts();
        for speed in [0.5, 0.8, 1.25, 1.5, 2.0] {
            let stretched = apply_speed(audio.clone(), speed).unwrap();
            let moved = stretch_words(words.clone(), audio.len(), stretched.len());
            let found = onsets(&stretched, words.len());
            assert_eq!(found.len(), words.len(), "speed {speed}");
            let tolerance = stretched.len() as f64 * 0.02;
            for (word, onset) in moved.iter().zip(&found) {
                let off = (word.start as f64 - *onset as f64).abs();
                assert!(
                    off <= tolerance,
                    "speed {speed}: word at {} heard at {onset}, {off} samples off",
                    word.start
                );
                assert!(word.end <= stretched.len() as u64);
            }
        }
        // At speed 1.0 nothing moves.
        assert_eq!(stretch_words(words.clone(), 100, 100), words);
    }

    #[test]
    fn time_stretch_keeps_audio_too_short_to_stretch() {
        let input = sine(0.01);
        assert_eq!(time_stretch(input.clone(), 2.0).unwrap(), input);
    }
}
