//! Every voice that can read now, from the system and from the models, behind one [`Synthesizer`].
//!
//! The id of a voice names its engine first: `apple/com.apple.voice.premium.pt-BR.Luciana`,
//! `kokoro/af_heart`.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use audie_contract::Voice;
use audie_core::{InstalledVoice, voices_to_read};
use audie_settings::SettingsStore;
use audie_speech::{
    Cancel, Recent, Runs, SpeechError, Synthesizer, SynthesizerInfo, TtsRequest, TtsSink,
    WordTiming,
};
use audie_text::language::Lang;
use audie_worker::RemoteSynthesizer;
#[cfg(target_os = "macos")]
use {audie_stretch::AtAnySpeed, audie_tts_apple::AppleVoices};

use crate::models::Models;
use crate::workers::{EspeakFiles, VoiceModel, start_voices};

const APPLE: &str = "apple";

const KOKORO: &str = "kokoro";

/// The models that speak, best first, by id and by the name the person sees.
const MODELS: [(&str, &str); 1] = [(KOKORO, "Kokoro")];

fn installed_voice(voice: &Voice) -> InstalledVoice {
    InstalledVoice {
        id: voice.id.clone(),
        language: voice.language.clone(),
    }
}

pub(crate) struct Voices {
    models: Arc<Models>,
    espeak: EspeakFiles,
    /// Asking the system takes a tenth of a second or more, too long for every reading.
    known: Mutex<Vec<Voice>>,
    /// By model. A text in two languages can use two.
    running: Mutex<HashMap<&'static str, RemoteSynthesizer>>,
    recent: Recent,
}

impl Voices {
    pub(crate) fn new(models: Arc<Models>, espeak: EspeakFiles) -> Self {
        Self {
            models,
            espeak,
            known: Mutex::default(),
            running: Mutex::default(),
            recent: Recent::default(),
        }
    }

    /// Looks for them again: the person can install a voice of the system while the app runs.
    pub(crate) fn refresh(&self) -> Vec<Voice> {
        let mut found = Vec::new();
        for (id, source) in MODELS {
            let Some(folder) = self.models.installed_folder(id) else {
                continue;
            };
            match audie_tts_onnx::installed_voices(&folder) {
                Ok(voices) => found.extend(voices.into_iter().map(|voice| Voice {
                    id: format!("{id}/{}", voice.id),
                    name: voice.name,
                    language: voice.language,
                    source: Some(source.to_owned()),
                    automatic: false,
                })),
                Err(error) => tracing::error!(%error, id, "the voices of a model did not open"),
            }
        }
        #[cfg(target_os = "macos")]
        found.extend(
            audie_tts_apple::installed_voices()
                .into_iter()
                .map(|voice| Voice {
                    id: format!("{APPLE}/{}", voice.id),
                    name: voice.name,
                    language: voice.language,
                    source: None,
                    automatic: false,
                }),
        );
        // The rest of the app only prepares text in these languages.
        found.retain(|voice| Lang::from_tag(&voice.language).is_some());
        let installed: Vec<_> = found.iter().map(installed_voice).collect();
        for (_, id) in voices_to_read(&installed, &BTreeMap::new(), "") {
            for voice in found.iter_mut().filter(|voice| voice.id == id) {
                voice.automatic = true;
            }
        }
        let mut known = lock(&self.known);
        if *known != found {
            // A voice may have been put in the place of another with the same id.
            self.recent.clear();
            known.clone_from(&found);
        }
        drop(known);
        found
    }

    pub(crate) fn installed(&self) -> Vec<InstalledVoice> {
        let known = lock(&self.known).clone();
        let known = if known.is_empty() {
            self.refresh()
        } else {
            known
        };
        known.iter().map(installed_voice).collect()
    }

    pub(crate) fn find(&self, id: &str) -> Option<Voice> {
        let known = lock(&self.known);
        known.iter().find(|voice| voice.id == id).cloned()
    }

    /// Ends the workers nobody used for a while. One that is reading is left alone.
    pub(crate) fn end_idle(&self) {
        self.recent.clear_if_idle();
        if let Ok(mut running) = self.running.try_lock() {
            for engine in running.values_mut() {
                engine.end_if_idle();
            }
        }
    }

    /// Lets go of a model that is about to be removed. Waits for the reading that uses it.
    pub(crate) fn forget(&self, model: &str) {
        self.recent.clear();
        lock(&self.running).remove(model);
    }

    /// Has the model of a voice ready before it is asked to read, which takes a second or more. A
    /// voice of the system needs nothing.
    pub(crate) fn warm_up(&self, voice: &str) -> Result<(), SpeechError> {
        match voice.split_once('/') {
            None | Some((APPLE, _)) => Ok(()),
            Some((model, _)) => self.with_model(model, voice, &Cancel::new(), |_| Ok(())),
        }
    }

    /// What `use_it` does with the model, which is loaded first if it is not.
    fn with_model(
        &self,
        model: &str,
        voice: &str,
        cancel: &Cancel,
        use_it: impl FnOnce(&mut RemoteSynthesizer) -> Result<(), SpeechError>,
    ) -> Result<(), SpeechError> {
        let unknown = || SpeechError::UnknownVoice {
            voice: voice.to_owned(),
        };
        let (id, _) = MODELS
            .into_iter()
            .find(|(id, ..)| *id == model)
            .ok_or_else(unknown)?;
        let mut running = lock(&self.running);
        if !running.contains_key(id) {
            let folder = self
                .models
                .installed_folder(id)
                .ok_or(SpeechError::ModelMissing)?;
            let model = VoiceModel {
                folder,
                espeak: self.espeak.clone(),
            };
            running.insert(id, start_voices(model, cancel)?);
        }
        use_it(running.get_mut(id).ok_or_else(unknown)?)
    }
}

/// The voices as the engine of the reading pipeline. The same text read again does not wait for them.
pub(crate) struct AnyVoice(pub(crate) Arc<Voices>);

impl Synthesizer for AnyVoice {
    fn info(&self) -> SynthesizerInfo {
        Engines(&self.0).info()
    }

    fn synthesize(
        &mut self,
        request: &TtsRequest,
        sink: &mut dyn TtsSink,
        cancel: &Cancel,
    ) -> Result<(), SpeechError> {
        self.0
            .recent
            .synthesize(&mut Engines(&self.0), request, sink, cancel)
    }
}

/// The engine that each voice names.
struct Engines<'a>(&'a Voices);

impl Synthesizer for Engines<'_> {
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
        cancel: &Cancel,
    ) -> Result<(), SpeechError> {
        let Some((engine, voice)) = request.voice.split_once('/') else {
            return Err(SpeechError::UnknownVoice {
                voice: request.voice.clone(),
            });
        };
        let request = TtsRequest {
            voice: voice.to_owned(),
            ..request.clone()
        };
        #[cfg(target_os = "macos")]
        if engine == APPLE {
            let mut voices = AtAnySpeed::new(AppleVoices, audie_tts_apple::speed_range);
            return voices.synthesize(&request, sink, cancel);
        }
        self.0.with_model(engine, &request.voice, cancel, |engine| {
            engine.synthesize(&request, sink, cancel)
        })
    }
}

/// The id a voice of audie 0.4 has here (`af_heart`, `apple:pt-BR:com.apple...`).
pub(crate) fn id_from_old(old: &str) -> String {
    if let Some(voice) = old.strip_prefix("apple:") {
        let id = voice.split_once(':').map_or(voice, |(_, id)| id);
        return format!("{APPLE}/{id}");
    }
    format!("{KOKORO}/{}", instead_of(old).unwrap_or(old))
}

/// The voice of Kokoro that speaks for one of Canora Portuguese, which left the app after 0.7.
fn instead_of(voice: &str) -> Option<&'static str> {
    match voice {
        "pf_beatriz" => Some("pf_dora"),
        "pm_rafael" => Some("pm_alex"),
        _ => None,
    }
}

/// Who had chosen a voice of Canora hears the one of Kokoro that took its place.
pub(crate) fn replace_retired(settings: &SettingsStore) {
    let mut voices = settings.current().settings.reading.voices;
    let mut any = false;
    for voice in voices.values_mut() {
        let new = voice
            .strip_prefix("canora-portuguese/")
            .map(|voice| instead_of(voice).unwrap_or(voice).to_owned());
        if let Some(new) = new {
            *voice = format!("{KOKORO}/{new}");
            any = true;
        }
    }
    if any && let Err(error) = settings.update(|settings| settings.reading.voices = voices) {
        tracing::error!(%error, "a voice that left the app is still in the settings");
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_voice_of_the_older_version_is_still_the_same_voice() {
        assert_eq!(id_from_old("pf_beatriz"), "kokoro/pf_dora");
        assert_eq!(id_from_old("pm_rafael"), "kokoro/pm_alex");
        assert_eq!(id_from_old("af_heart"), "kokoro/af_heart");
        assert_eq!(
            id_from_old("apple:pt-BR:com.apple.voice.compact.pt-BR.Luciana"),
            "apple/com.apple.voice.compact.pt-BR.Luciana"
        );
    }

    #[test]
    fn a_chosen_voice_of_canora_gives_way_to_one_of_kokoro() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("settings.json");
        let saved = r#"{"reading": {"voices": {"pt": "canora-portuguese/pm_rafael",
            "es": "canora-portuguese/ef_dora",
            "en": "apple/samantha"}, "speed": 150}}"#;
        std::fs::write(&file, saved).unwrap();
        replace_retired(&SettingsStore::open(file.clone()));
        let reading = SettingsStore::open(file).current().settings.reading;
        assert_eq!(
            reading.voices.into_iter().collect::<Vec<_>>(),
            [
                ("en".to_owned(), "apple/samantha".to_owned()),
                ("es".to_owned(), "kokoro/ef_dora".to_owned()),
                ("pt".to_owned(), "kokoro/pm_alex".to_owned())
            ]
        );
        assert_eq!(reading.speed, 105);
    }

    #[test]
    fn settings_with_no_voice_of_canora_are_not_saved_again() {
        let folder = tempfile::tempdir().unwrap();
        let settings = SettingsStore::open(folder.path().join("settings.json"));
        replace_retired(&settings);
        assert_eq!(settings.current().revision, 0);
    }
}
