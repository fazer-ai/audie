//! Reading a chunk by language: the voice of each language and the
//! synthesis of a chunk's parts, joined into one piece of audio.

use super::*;
use crate::model_families::{EngineWord, SynthesisRequest};
use crate::timeline::builder::PartPlacement;
use std::cell::RefCell;
use std::ops::Range;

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
    #[cfg(test)]
    pub(super) fn parts<'a>(&'a self, runs: &[crate::language::Segment]) -> Vec<Part<'a>> {
        self.parts_with_runs(runs)
            .into_iter()
            .map(|(part, _)| part)
            .collect()
    }

    /// [`Self::parts`], each with the indices of the runs it reads.
    pub(super) fn parts_with_runs<'a>(
        &'a self,
        runs: &[crate::language::Segment],
    ) -> Vec<(Part<'a>, Range<usize>)> {
        let mut parts: Vec<(Part<'a>, Range<usize>)> = Vec::new();
        for (i, run) in runs.iter().enumerate() {
            let (voice, lang) = self.for_language(run.lang);
            let on_companion = self.on_companion(run.lang);
            match parts.last_mut() {
                Some((last, indices))
                    if last.1 == voice && last.2 == lang && last.3 == on_companion =>
                {
                    last.0.push_str(&run.text);
                    indices.end = i + 1;
                }
                _ => parts.push(((run.text.clone(), voice, lang, on_companion), i..i + 1)),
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

/// What the read learns about a chunk's parts while they are synthesized,
/// for the chunk's timeline (see `ChunkTrack`).
pub(super) trait PartTimeline {
    /// Part `index`, reading `runs` (indices into the chunk's runs), starts
    /// right after all the audio handed over so far in the chunk. A part
    /// joined to others is announced when its join is handed over, and
    /// [`PartTimeline::place_part`] follows.
    fn on_part(&mut self, index: usize, runs: Range<usize>);
    /// Where part `index` landed in the audio of its join.
    fn place_part(&mut self, index: usize, placement: PartPlacement);
    /// A word the engine reported for the current part.
    fn on_word(&mut self, word: EngineWord);
    /// `len` samples at `rate` of the current part's own audio.
    fn on_part_audio(&mut self, len: u64, rate: u32);
    /// `len` samples at `rate` handed over for the chunk.
    fn on_delivered(&mut self, len: u64, rate: u32);
}

/// No timeline: for callers that only want the audio.
impl PartTimeline for () {
    fn on_part(&mut self, _: usize, _: Range<usize>) {}
    fn place_part(&mut self, _: usize, _: PartPlacement) {}
    fn on_word(&mut self, _: EngineWord) {}
    fn on_part_audio(&mut self, _: u64, _: u32) {}
    fn on_delivered(&mut self, _: u64, _: u32) {}
}

/// Synthesizes one chunk, each run with the voice of its language, on the
/// selected model or, for a language it does not declare, on the
/// companion. A chunk with a single voice is one call (and streams, when
/// the engine does). With several, an engine that streams reads them one
/// after another, and otherwise the parts are joined without the long
/// silence at each part's edges (see [`join_parts`]). Every call goes
/// through [`SpeechEngine::synthesize_timed`], and `timeline` learns where
/// each part and each word the engine reports lands in the chunk.
#[allow(clippy::too_many_arguments)]
pub(super) fn synthesize_by_language(
    engine: &mut dyn SpeechEngine,
    mut companion: Option<&mut dyn SpeechEngine>,
    runs: &[crate::language::Segment],
    voices: &LanguageVoices,
    speed: f32,
    on_audio: &mut crate::model_families::openai_compatible::AudioSink<'_>,
    timeline: &mut dyn PartTimeline,
    control: &StreamControl<'_>,
) -> Result<(), String> {
    let parts = voices.parts_with_runs(runs);
    let any_companion = parts.iter().any(|(p, _)| p.3);
    let timeline = RefCell::new(timeline);
    // Audio handed over as it comes: the part's own, at its place.
    let mut deliver = |samples: Vec<f32>, rate: u32| {
        if !samples.is_empty() && rate != 0 {
            let mut timeline = timeline.borrow_mut();
            timeline.on_part_audio(samples.len() as u64, rate);
            timeline.on_delivered(samples.len() as u64, rate);
        }
        on_audio(samples, rate);
    };
    match parts.as_slice() {
        [] => Ok(()),
        [((text, voice, None, on_companion), part_runs)] => {
            timeline.borrow_mut().on_part(0, part_runs.clone());
            let req = SynthesisRequest {
                text,
                voice,
                lang: None,
                speed,
            };
            let engine: &mut dyn SpeechEngine = match companion.as_deref_mut() {
                Some(companion) if *on_companion => companion,
                _ => engine,
            };
            engine.synthesize_timed(
                &req,
                &mut deliver,
                &mut |word| timeline.borrow_mut().on_word(word),
                control,
            )
        }
        // Read one after another as they stream, each in the voice's own
        // language, as a streamed part has always been.
        _ if engine.streams() && !any_companion => {
            for (index, ((text, voice, _, _), part_runs)) in parts.iter().enumerate() {
                if !(control.keep_going)() {
                    break;
                }
                timeline.borrow_mut().on_part(index, part_runs.clone());
                let req = SynthesisRequest {
                    text,
                    voice,
                    lang: None,
                    speed,
                };
                engine.synthesize_timed(
                    &req,
                    &mut deliver,
                    &mut |word| timeline.borrow_mut().on_word(word),
                    control,
                )?;
            }
            Ok(())
        }
        _ => {
            // Each part is gathered whole (nothing is handed over until its
            // join), so the player's room never holds a part back.
            let keep_going = control.keep_going;
            let gather = StreamControl {
                keep_going,
                has_room: &|| true,
            };
            let mut group = JoinGroup::default();
            for (index, ((text, voice, lang, on_companion), part_runs)) in parts.iter().enumerate()
            {
                if !keep_going() {
                    return Ok(());
                }
                let req = SynthesisRequest {
                    text,
                    voice,
                    lang: *lang,
                    speed,
                };
                let mut samples: Vec<f32> = Vec::new();
                let mut rate = 0;
                let mut words: Vec<EngineWord> = Vec::new();
                {
                    let engine: &mut dyn SpeechEngine = match companion.as_deref_mut() {
                        Some(companion) if *on_companion => companion,
                        _ => &mut *engine,
                    };
                    engine.synthesize_timed(
                        &req,
                        &mut |piece, r| {
                            if !piece.is_empty() && r != 0 {
                                rate = r;
                                samples.extend_from_slice(&piece);
                            }
                        },
                        &mut |word| words.push(word),
                        &gather,
                    )?;
                }
                // A stopped read hands over nothing it gathered.
                if !keep_going() {
                    return Ok(());
                }
                // Parts at another rate cannot be joined: what came before
                // is handed over first.
                if group.rate != 0 && rate != 0 && rate != group.rate {
                    group.hand_over(&timeline, on_audio);
                }
                if rate != 0 {
                    group.rate = rate;
                }
                group.parts.push(GatheredPart {
                    index,
                    runs: part_runs.clone(),
                    samples,
                    rate,
                    words,
                });
            }
            group.hand_over(&timeline, on_audio);
            Ok(())
        }
    }
}

/// A part synthesized whole, waiting for its join.
struct GatheredPart {
    index: usize,
    runs: Range<usize>,
    samples: Vec<f32>,
    rate: u32,
    words: Vec<EngineWord>,
}

/// Consecutive parts at one rate, joined before they are handed over.
#[derive(Default)]
struct JoinGroup {
    rate: u32,
    parts: Vec<GatheredPart>,
}

impl JoinGroup {
    /// Joins the parts gathered so far and hands them over. The timeline
    /// learns of each part, its words and its place in the join first, so
    /// every part starts where the joined audio does.
    fn hand_over(
        &mut self,
        timeline: &RefCell<&mut dyn PartTimeline>,
        on_audio: &mut crate::model_families::openai_compatible::AudioSink<'_>,
    ) {
        let parts = std::mem::take(&mut self.parts);
        if parts.is_empty() {
            return;
        }
        let rate = self.rate;
        let mut audio = Vec::with_capacity(parts.len());
        {
            let mut timeline = timeline.borrow_mut();
            for part in &parts {
                timeline.on_part(part.index, part.runs.clone());
                if !part.samples.is_empty() {
                    timeline.on_part_audio(part.samples.len() as u64, part.rate);
                }
                for word in &part.words {
                    timeline.on_word(word.clone());
                }
            }
        }
        let indices: Vec<usize> = parts.iter().map(|p| p.index).collect();
        for part in parts {
            audio.push(part.samples);
        }
        let (joined, placements) = join_parts(audio, rate);
        let mut timeline = timeline.borrow_mut();
        for (index, placement) in indices.into_iter().zip(placements) {
            timeline.place_part(index, placement);
        }
        if !joined.is_empty() {
            timeline.on_delivered(joined.len() as u64, rate);
            drop(timeline);
            on_audio(joined, rate);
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
/// short crossfade. The outer edges stay as they are. Returns the joined
/// audio and, for each part, where it landed (see [`PartPlacement`]).
pub(super) fn join_parts(parts: Vec<Vec<f32>>, rate: u32) -> (Vec<f32>, Vec<PartPlacement>) {
    let keep = (EDGE_SILENCE_KEPT * rate as f32) as usize;
    let fade = (JUNCTION_CROSSFADE * rate as f32) as usize;
    let count = parts.len();
    let mut out: Vec<f32> = Vec::new();
    let mut placements = Vec::with_capacity(count);
    for (i, mut audio) in parts.into_iter().enumerate() {
        if audio.is_empty() {
            placements.push(PartPlacement {
                dst_start: out.len() as u64,
                src_trim: 0,
                len: 0,
            });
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
            let trim = loud_start.saturating_sub(keep);
            audio.drain(..trim);
            let overlap = fade.min(out.len()).min(audio.len());
            let start = out.len() - overlap;
            placements.push(PartPlacement {
                dst_start: start as u64,
                src_trim: trim as u64,
                len: audio.len() as u64,
            });
            for k in 0..overlap {
                let t = (k + 1) as f32 / (overlap as f32 + 1.0);
                out[start + k] = out[start + k] * (1.0 - t) + audio[k] * t;
            }
            out.extend_from_slice(&audio[overlap..]);
        } else {
            placements.push(PartPlacement {
                dst_start: out.len() as u64,
                src_trim: 0,
                len: audio.len() as u64,
            });
            out.extend_from_slice(&audio);
        }
    }
    (out, placements)
}
