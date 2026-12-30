//! Dictation with the model the person chose, in a worker that starts when it is first needed.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use audie_contract::{self as contract, AppError, DictationSettings, SendWith};
use audie_core::{DictationDriver, DictationOptions, Rewrite};
use audie_dictation::cleanup::{Cleanup, Fillers};
use audie_platform::SendKey;
use audie_session::DictationEffect;
use audie_settings::SettingsStore;
use audie_speech::{Cancel, SpeechError, SttOptions, Transcriber, TranscriberInfo, Transcript};
use audie_worker::RemoteTranscriber;

use crate::language::own_language;
use crate::models::Models;
use crate::system;
use crate::workers::{DictationModel, start_dictation};

pub(crate) struct DictationEngine {
    models: Arc<Models>,
    settings: Arc<SettingsStore>,
    running: Mutex<Option<Running>>,
}

struct Running {
    model: DictationModel,
    engine: RemoteTranscriber,
}

impl DictationEngine {
    pub(crate) fn new(models: Arc<Models>, settings: Arc<SettingsStore>) -> Self {
        Self {
            models,
            settings,
            running: Mutex::new(None),
        }
    }

    /// Why there is no dictation here. Asked before a file is picked, and not after.
    pub(crate) fn check(&self) -> Result<(), AppError> {
        if system::is_intel_on_apple() {
            return Err(AppError::new("intel_on_apple"));
        }
        let settings = self.settings.current().settings;
        let model = settings.dictation.model.as_deref();
        self.models
            .dictation_file(model, &own_language(&settings))
            .map(drop)
            .ok_or_else(|| AppError::new("model_missing"))
    }

    pub(crate) fn end_idle(&self) {
        if let Ok(mut running) = self.running.try_lock()
            && let Some(running) = running.as_mut()
        {
            running.engine.end_if_idle();
        }
    }

    /// Lets go of the model, which is about to be removed. Waits for the dictation that uses it.
    pub(crate) fn forget(&self) {
        *self.lock() = None;
    }

    /// Loads the model while the person still speaks.
    fn warm_up(&self) {
        let mut running = self.lock();
        let ready = self
            .chosen(&mut running, &Cancel::new())
            .and_then(RemoteTranscriber::prepare);
        if let Err(error) = ready {
            // The transcription tries again, and says why it failed.
            tracing::warn!(%error, "the dictation model was not ready ahead of time");
        }
    }

    /// The engine for the settings of now, which may not be the ones it was started with.
    fn chosen<'a>(
        &self,
        running: &'a mut Option<Running>,
        cancel: &Cancel,
    ) -> Result<&'a mut RemoteTranscriber, SpeechError> {
        let settings = self.settings.current().settings;
        let file = self
            .models
            .dictation_file(
                settings.dictation.model.as_deref(),
                &own_language(&settings),
            )
            .ok_or(SpeechError::ModelMissing)?;
        let model = DictationModel { file };
        let kept = running.take().filter(|running| running.model == model);
        let running = running.insert(match kept {
            Some(kept) => kept,
            None => Running {
                engine: start_dictation(model.clone(), cancel)?,
                model,
            },
        });
        Ok(&mut running.engine)
    }

    fn lock(&self) -> MutexGuard<'_, Option<Running>> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The engine as the dictation pipeline takes it.
pub(crate) struct ChosenModel(pub(crate) Arc<DictationEngine>);

impl Transcriber for ChosenModel {
    fn info(&self) -> TranscriberInfo {
        TranscriberInfo {
            languages: Vec::new(),
            detects_language: true,
            runs: audie_speech::Runs::OnDevice,
        }
    }

    fn transcribe(
        &mut self,
        pcm: &[f32],
        options: &SttOptions,
        cancel: &Cancel,
    ) -> Result<Transcript, SpeechError> {
        let mut running = self.0.lock();
        self.0
            .chosen(&mut running, cancel)?
            .transcribe(pcm, options, cancel)
    }
}

/// Loads the model as soon as a recording starts, next to the pipeline that opens the microphone.
pub(crate) struct WarmUp<D> {
    pub(crate) pipeline: D,
    pub(crate) engine: Arc<DictationEngine>,
}

impl<D: DictationDriver> DictationDriver for WarmUp<D> {
    fn run(&mut self, effect: DictationEffect) {
        if matches!(effect, DictationEffect::StartRecording(_)) {
            let engine = Arc::clone(&self.engine);
            let started = std::thread::Builder::new()
                .name("dictation-warm-up".to_owned())
                .spawn(move || engine.warm_up());
            if let Err(error) = started {
                tracing::warn!(%error, "could not load the dictation model ahead of time");
            }
        }
        self.pipeline.run(effect);
    }
}

pub(crate) fn options(settings: DictationSettings, tidy: Option<Rewrite>) -> DictationOptions {
    DictationOptions {
        language: settings.spoken_language,
        cleanup: Cleanup {
            custom_words: settings.words,
            fillers: match settings.fillers {
                contract::Fillers::Keep => Fillers::Keep,
                contract::Fillers::Sounds => Fillers::Sounds,
                contract::Fillers::SoundsAndWords => Fillers::SoundsAndMarkers,
            },
            ..Cleanup::default()
        },
        trailing_space: false,
        tidy,
        send: match settings.send {
            SendWith::Nothing => None,
            SendWith::Enter => Some(SendKey::Enter),
            SendWith::ModifierEnter => Some(SendKey::ModifierEnter),
        },
    }
}
