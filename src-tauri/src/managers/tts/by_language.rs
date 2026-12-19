//! Reading a chunk by language: the voice of each language and the
//! synthesis of a chunk's parts, joined into one piece of audio.

use super::*;

/// The voice that reads each language of a read, the espeak-ng language
/// it phonemizes in when the voice is not of that language, and whether
/// the companion model reads it (see [`companion`]).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct LanguageVoices {
    /// Main language first.
    entries: Vec<(Lang, String, Option<&'static str>, bool)>,
}

/// One part of a chunk: its text, voice, espeak-ng language and whether
/// the companion model reads it.
pub(super) type Part<'a> = (String, &'a str, Option<&'static str>, bool);

/// What the companion of a read offers: the languages the selected model
/// declares, and the companion's languages and voices.
#[derive(Debug, Clone, Copy)]
pub(super) struct CompanionVoices<'a> {
    pub(super) main_declares: &'a [Lang],
    pub(super) declares: &'a [Lang],
    pub(super) voices: &'a [String],
}

/// The voice a language gets when none was chosen: the one the comparison
/// picked, when the model has it.
pub(super) fn preferred_voices(lang: Lang) -> &'static [&'static str] {
    match lang {
        Lang::PtBr => &["pf_beatriz", "pf_dora"],
        Lang::EnUs => &["af_heart"],
        Lang::EnGb => &["bf_emma"],
        Lang::Es => &["ef_dora"],
        Lang::Fr => &["ff_siwis"],
        Lang::Hi => &["hf_alpha"],
        Lang::It => &["if_sara"],
        Lang::Ja => &["jf_alpha"],
        Lang::Zh => &["zf_xiaobei"],
    }
}

/// A voice of `lang` among `available` (Kokoro's or the Mac's): `chosen`
/// when it is one, else the preferred one, else the first (for the Mac,
/// listed best first, the best one installed).
pub(super) fn kokoro_voice_for(
    lang: Lang,
    chosen: Option<&str>,
    available: &[String],
) -> Option<String> {
    use crate::model_families::apple_system::voice_key;
    let of_lang = |v: &&String| Lang::of_voice(v) == Some(lang);
    if let Some(chosen) = chosen {
        if let Some(voice) = available
            .iter()
            .filter(of_lang)
            .find(|v| voice_key(v).eq_ignore_ascii_case(voice_key(chosen)))
        {
            return Some(voice.clone());
        }
    }
    preferred_voices(lang)
        .iter()
        .find_map(|p| available.iter().find(|v| v.as_str() == *p))
        .or_else(|| available.iter().find(of_lang))
        .cloned()
}

impl LanguageVoices {
    /// For Kokoro and the Mac voices, each language reads with its chosen
    /// voice, or a voice of that language. A language the model has no
    /// voice for is read by the main voice, with that language's
    /// pronunciation on Kokoro (a Mac voice reads it in its own). Other
    /// engines have a single voice of their own, which reads every language.
    pub(super) fn resolve(
        choice: &crate::settings::LanguageChoice,
        engine: Option<&EngineType>,
        available: &[String],
    ) -> Self {
        let fallback = available
            .first()
            .cloned()
            .unwrap_or_else(|| "af_heart".to_string());
        if !matches!(engine, Some(EngineType::Kokoro | EngineType::AppleSystem)) {
            return Self {
                entries: choice
                    .languages
                    .all()
                    .map(|l| (l, fallback.clone(), None, false))
                    .collect(),
            };
        }
        let langs = choice.languages;
        let primary = kokoro_voice_for(langs.primary, choice.primary_voice.as_deref(), available);
        let main_voice = primary.clone().unwrap_or(fallback);
        let mut entries = vec![(
            langs.primary,
            main_voice.clone(),
            primary.is_none().then(|| langs.primary.espeak()),
            false,
        )];
        if let Some(secondary) = langs.secondary {
            entries.push(
                match kokoro_voice_for(secondary, choice.secondary_voice.as_deref(), available) {
                    Some(voice) => (secondary, voice, None, false),
                    None => (secondary, main_voice, Some(secondary.espeak()), false),
                },
            );
        }
        Self { entries }
    }

    /// As [`Self::resolve`], then each read language the selected model
    /// does not declare goes to the companion, with its voice of that
    /// language (the chosen one when the companion has it).
    pub(super) fn resolve_with(
        choice: &crate::settings::LanguageChoice,
        engine: Option<&EngineType>,
        available: &[String],
        companion: Option<CompanionVoices<'_>>,
    ) -> Self {
        let mut voices = Self::resolve(choice, engine, available);
        let Some(companion) = companion.filter(|_| engine == Some(&EngineType::Kokoro)) else {
            return voices;
        };
        for entry in &mut voices.entries {
            let lang = entry.0;
            if companion.main_declares.contains(&lang) || !companion.declares.contains(&lang) {
                continue;
            }
            let chosen = if lang == choice.languages.primary {
                choice.primary_voice.as_deref()
            } else {
                choice.secondary_voice.as_deref()
            };
            if let Some(voice) = kokoro_voice_for(lang, chosen, companion.voices) {
                *entry = (lang, voice, None, true);
            }
        }
        voices
    }

    /// Whether the companion reads any language of the read.
    pub(super) fn uses_companion(&self) -> bool {
        self.entries.iter().any(|e| e.3)
    }

    /// The voice and espeak-ng language for `lang` (the main voice for a
    /// language the read does not have).
    pub(super) fn for_language(&self, lang: Lang) -> (&str, Option<&'static str>) {
        let entry = self
            .entries
            .iter()
            .find(|e| e.0 == lang)
            .unwrap_or(&self.entries[0]);
        (&entry.1, entry.2)
    }

    /// The runs of a chunk grouped by voice: consecutive runs with the same
    /// voice and pronunciation are read in one call.
    pub(super) fn parts<'a>(&'a self, runs: &[crate::language::Segment]) -> Vec<Part<'a>> {
        let mut parts: Vec<Part<'a>> = Vec::new();
        for run in runs {
            let (voice, lang) = self.for_language(run.lang);
            let on_companion = self.on_companion(run.lang);
            match parts.last_mut() {
                Some(last) if last.1 == voice && last.2 == lang && last.3 == on_companion => {
                    last.0.push_str(&run.text)
                }
                _ => parts.push((run.text.clone(), voice, lang, on_companion)),
            }
        }
        parts
    }

    /// Whether the companion reads `lang`.
    pub(super) fn on_companion(&self, lang: Lang) -> bool {
        self.entries
            .iter()
            .find(|e| e.0 == lang)
            .is_some_and(|e| e.3)
    }
}

/// Synthesizes one chunk, each run with the voice of its language, on the
/// selected model or, for a language it does not declare, on the
/// companion. A chunk with a single voice is one call (and streams, when
/// the engine does). With several, an engine that streams reads them one
/// after another, and otherwise the parts are joined without the long
/// silence at each part's edges (see [`join_parts`]).
#[allow(clippy::too_many_arguments)]
pub(super) fn synthesize_by_language(
    engine: &mut dyn SpeechEngine,
    mut companion: Option<&mut dyn SpeechEngine>,
    runs: &[crate::language::Segment],
    voices: &LanguageVoices,
    speed: f32,
    on_audio: &mut crate::model_families::openai_compatible::AudioSink<'_>,
    control: &StreamControl<'_>,
) -> Result<(), String> {
    let parts = voices.parts(runs);
    let any_companion = parts.iter().any(|p| p.3);
    match parts.as_slice() {
        [] => Ok(()),
        [(text, voice, None, on_companion)] => match companion.as_deref_mut() {
            Some(companion) if *on_companion => {
                companion.synthesize_streaming(text, voice, speed, on_audio, control)
            }
            _ => engine.synthesize_streaming(text, voice, speed, on_audio, control),
        },
        _ if engine.streams() && !any_companion => {
            for (text, voice, _, _) in &parts {
                if !(control.keep_going)() {
                    break;
                }
                engine.synthesize_streaming(text, voice, speed, on_audio, control)?;
            }
            Ok(())
        }
        _ => {
            let mut rate = 0;
            let mut audio = Vec::with_capacity(parts.len());
            for (text, voice, lang, on_companion) in &parts {
                if !(control.keep_going)() {
                    return Ok(());
                }
                let result = match companion.as_deref_mut() {
                    Some(companion) if *on_companion => {
                        companion.synthesize_in(text, voice, *lang, speed)?
                    }
                    _ => engine.synthesize_in(text, voice, *lang, speed)?,
                };
                // Parts at another rate cannot be joined: what came before
                // is handed over first.
                if rate != 0 && result.sample_rate != rate {
                    let joined = join_parts(std::mem::take(&mut audio), rate);
                    if !joined.is_empty() {
                        on_audio(joined, rate);
                    }
                }
                rate = result.sample_rate;
                audio.push(result.samples);
            }
            let joined = join_parts(audio, rate);
            if !joined.is_empty() {
                on_audio(joined, rate);
            }
            Ok(())
        }
    }
}

/// At a junction between two parts of a chunk, at most this much of each
/// side's edge silence is kept.
pub(super) const EDGE_SILENCE_KEPT: f32 = 0.12;
/// Amplitude below which a sample counts as silence at a part's edge.
pub(super) const PART_SILENCE_THRESHOLD: f32 = 0.01;
/// Crossfade at a junction, as Kokoro joins its own chunks.
pub(super) const JUNCTION_CROSSFADE: f32 = 0.01;

/// Joins the audio of consecutive parts: at each junction the edge silence
/// of both sides is cut to [`EDGE_SILENCE_KEPT`], then the two overlap in a
/// short crossfade. The outer edges stay as they are.
pub(super) fn join_parts(parts: Vec<Vec<f32>>, rate: u32) -> Vec<f32> {
    let keep = (EDGE_SILENCE_KEPT * rate as f32) as usize;
    let fade = (JUNCTION_CROSSFADE * rate as f32) as usize;
    let count = parts.len();
    let mut out: Vec<f32> = Vec::new();
    for (i, mut audio) in parts.into_iter().enumerate() {
        if audio.is_empty() {
            continue;
        }
        if i + 1 < count {
            let loud_end = audio
                .iter()
                .rposition(|s| s.abs() > PART_SILENCE_THRESHOLD)
                .map_or(0, |p| p + 1);
            audio.truncate((loud_end + keep).min(audio.len()));
        }
        if i > 0 && !out.is_empty() {
            let loud_start = audio
                .iter()
                .position(|s| s.abs() > PART_SILENCE_THRESHOLD)
                .unwrap_or(audio.len());
            audio.drain(..loud_start.saturating_sub(keep));
            let overlap = fade.min(out.len()).min(audio.len());
            let start = out.len() - overlap;
            for k in 0..overlap {
                let t = (k + 1) as f32 / (overlap as f32 + 1.0);
                out[start + k] = out[start + k] * (1.0 - t) + audio[k] * t;
            }
            out.extend_from_slice(&audio[overlap..]);
        } else {
            out.extend_from_slice(&audio);
        }
    }
    out
}
