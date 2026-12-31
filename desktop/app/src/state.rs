//! What the running app is made of, and how the parts are put together.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use audie_audio::{
    Device, MicrophonePreference, Player, Recorder, SystemMicrophones, SystemOutputs,
};
use audie_contract::{Activity, AppError, AppStatus, Devices, Topic, Trigger};
use audie_core::{
    Coordinator, CoordinatorHandle, DictationParts, DictationPipeline, Files, Previewer,
    ReadingOptions, ReadingParts, ReadingPipeline, RecorderMicrophone, voices_to_read,
};
use audie_history::History;
use audie_settings::SettingsStore;
use audie_speech::Speed;
use audie_text::language::{Lang, main_language};
use audie_text::pronunciation::PronunciationRule;
use tauri::{App, AppHandle, Manager as _};

use crate::assistance::Assistance;
use crate::dictation::{ChosenModel, DictationEngine, WarmUp};
use crate::feedback::Feedbacks;
use crate::keys::Keys;
use crate::language::own_language;
use crate::models::Models;
use crate::over_apps::{Follow, OverApps};
use crate::replay::Replay;
use crate::sounds::Sounds;
use crate::system::System;
use crate::voices::{self, AnyVoice, Voices};
use crate::workers::EspeakFiles;
use crate::{
    commands, dictation, files, history, old_version, permissions, shortcuts, tray, windows,
};

pub(crate) struct AppState {
    settings: Arc<SettingsStore>,
    core: CoordinatorHandle,
    /// Taken when the app ends, which stops what is running before the process goes away.
    coordinator: Mutex<Option<Coordinator>>,
    history: Result<Arc<History>, AppError>,
    models: Arc<Models>,
    voices: Arc<Voices>,
    dictation: Arc<DictationEngine>,
    files: Arc<Files>,
    previewer: Previewer,
    player: Player,
    recorder: Recorder,
    replay: Arc<Replay>,
    over_apps: Arc<OverApps>,
    system: System,
    assistance: Arc<Assistance>,
    sounds: Mutex<Sounds>,
    feedbacks: Feedbacks,
    /// The dictation of now was asked for with the shortcut that tidies.
    is_tidy_asked: Arc<AtomicBool>,
}

impl AppState {
    pub(crate) fn settings(&self) -> &SettingsStore {
        &self.settings
    }

    pub(crate) fn core(&self) -> &CoordinatorHandle {
        &self.core
    }

    pub(crate) fn history(&self) -> Result<&Arc<History>, AppError> {
        self.history.as_ref().map_err(Clone::clone)
    }

    pub(crate) fn replay(&self) -> &Replay {
        &self.replay
    }

    /// Plays an entry of the history from `at`, in milliseconds. A reading gives way to it, and it
    /// stays out of an open microphone.
    pub(crate) fn play_history(&self, id: String, at: u32) -> Result<(), AppError> {
        let is_dictating = || {
            !matches!(
                self.core.status().activity,
                Activity::Idle | Activity::Reading { .. }
            )
        };
        let sound = history::sound(self.history()?, &id)?;
        if is_dictating() {
            return Err(AppError::new("dictating"));
        }
        if self.core.status().activity != Activity::Idle {
            self.core.trigger(Trigger::Cancel);
        }
        let output = self.settings.current().settings.reading.output_device;
        self.replay
            .play(id, sound, at, output.map(audie_audio::DeviceId::new))
            .map_err(|error| {
                tracing::error!(%error, "could not play the history");
                AppError::new(error.code())
            })?;
        // A dictation may have started since the first look.
        if is_dictating() {
            self.replay.stop();
        }
        Ok(())
    }

    pub(crate) fn system(&self) -> &System {
        &self.system
    }

    pub(crate) fn over_apps(&self) -> &OverApps {
        &self.over_apps
    }

    pub(crate) fn assistance(&self) -> &Assistance {
        &self.assistance
    }

    pub(crate) fn feedbacks(&self) -> &Feedbacks {
        &self.feedbacks
    }

    pub(crate) fn sounds(&self) -> MutexGuard<'_, Sounds> {
        self.sounds.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A key that dictates went down. The one that ends a dictation can ask for more, never for less.
    pub(crate) fn dictate_asked(&self, tidy: bool) {
        if matches!(self.core.status().activity, Activity::Recording { .. }) {
            self.is_tidy_asked.fetch_or(tidy, Ordering::Relaxed);
        } else {
            self.is_tidy_asked.store(tidy, Ordering::Relaxed);
        }
    }

    /// The language `text` is in, among the ones there is a voice for, and that voice.
    pub(crate) fn voice_for(&self, text: &str) -> Result<(Lang, String), AppError> {
        let settings = self.settings.current().settings;
        let own = own_language(&settings);
        let voices = voices_to_read(&self.voices.installed(), &settings.reading.voices, &own);
        // A word or two do not tell the language, so it is the person's.
        let languages: Vec<Lang> = voices.iter().map(|(language, _)| *language).collect();
        let language = if text.split_whitespace().count() > 3 {
            main_language(text, &languages)
        } else {
            languages.first().copied()
        };
        voices
            .into_iter()
            .find(|(spoken, _)| Some(*spoken) == language)
            .ok_or_else(|| AppError::new("model_missing"))
    }

    pub(crate) fn models(&self) -> &Models {
        &self.models
    }

    pub(crate) fn voices(&self) -> &Voices {
        &self.voices
    }

    pub(crate) fn dictation(&self) -> &DictationEngine {
        &self.dictation
    }

    pub(crate) fn files(&self) -> &Files {
        &self.files
    }

    pub(crate) fn previewer(&self) -> &Previewer {
        &self.previewer
    }

    /// Unloads the model first: Windows does not delete a file that is open.
    pub(crate) fn remove_model(&self, id: &str) -> Result<(), AppError> {
        self.voices.forget(id);
        self.dictation.forget();
        self.models.remove(id)
    }

    pub(crate) fn devices(&self) -> Devices {
        let list = |devices: Result<Vec<Device>, _>, what| match devices {
            Ok(devices) => devices
                .into_iter()
                .map(|device| audie_contract::Device {
                    id: device.id.as_str().to_owned(),
                    name: device.name,
                })
                .collect(),
            Err(error) => {
                tracing::error!(%error, what, "could not list the devices");
                Vec::new()
            }
        };
        Devices {
            inputs: list(self.recorder.devices(), "microphones"),
            outputs: list(self.player.devices(), "outputs"),
        }
    }

    pub(crate) fn stop(&self) {
        let coordinator = self
            .coordinator
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        drop(coordinator);
        self.files.stop();
        self.replay.stop();
        self.over_apps.close();
        self.system.close();
    }
}

pub(crate) fn start(app: &App) -> Result<(), Box<dyn std::error::Error>> {
    let data = app.path().app_data_dir()?;
    let settings = Arc::new(SettingsStore::open(
        app.path().app_config_dir()?.join("settings.json"),
    ));
    tracing::info!(origin = ?settings.origin(), "settings open");
    old_version::bring_settings(&data, &settings);
    voices::replace_retired(&settings);
    let history = match History::open(&data) {
        Ok(history) => Ok(Arc::new(history)),
        Err(error) => {
            // Reading and dictating work without it.
            tracing::error!(%error, "the history did not open");
            Err(AppError::new(error.code()))
        }
    };
    let folder = data.join("speech-models");
    let had_canora = folder.join("canora-portuguese").is_dir();
    let models = Arc::new(Models::open(
        folder,
        data.join("models"),
        on_models_changed(app.handle().clone()),
    )?);
    // The voice that left the app was the only one of many people, and reading would stop working.
    if had_canora
        && models.installed_folder("kokoro").is_none()
        && let Err(error) = models.download("kokoro")
    {
        tracing::error!(
            code = error.code,
            "the voice in the place of Canora is not on its way"
        );
    }
    let voices = Arc::new(Voices::new(Arc::clone(&models), espeak(app)?));
    let dictation = Arc::new(DictationEngine::new(
        Arc::clone(&models),
        Arc::clone(&settings),
    ));
    let files = Arc::new(files::start(
        app.handle(),
        Arc::clone(&dictation),
        Arc::clone(&settings),
    )?);
    let system = System::new(app.handle());
    let player = Player::new(Arc::new(SystemOutputs));
    let recorder = Recorder::new(Arc::new(SystemMicrophones));

    let assistance = Arc::new(Assistance::new(Keys::new(app.config().identifier.clone())));
    let is_tidy_asked = Arc::new(AtomicBool::new(false));

    let over_apps = OverApps::start(app.handle(), &settings.current().settings)?;

    let replay = {
        let app = app.handle().clone();
        let changed = move || commands::announce(&app, Topic::Playback);
        Arc::new(Replay::new(player.clone(), changed))
    };

    let handle = app.handle().clone();
    let followed = Arc::clone(&over_apps);
    let replayed = Arc::clone(&replay);
    let given_way = Arc::clone(&files);
    let mut previewer = None;
    let coordinator = Coordinator::start(
        Box::new(move |status| {
            replayed.follow(status.activity);
            given_way.follow(status.activity);
            followed.follow(status);
            on_status(&handle, status);
        }),
        |reporter| {
            let reading = ReadingPipeline::start(
                ReadingParts {
                    selection: system.selection_reader(),
                    synthesizer: Box::new(AnyVoice(Arc::clone(&voices))),
                    player: player.clone(),
                    highlighter: Box::new(Follow::new(Arc::clone(&over_apps))),
                    options: reading_options(
                        Arc::clone(&settings),
                        Arc::clone(&voices),
                        Arc::clone(&assistance),
                    ),
                    on_read: on_read(app.handle().clone()),
                },
                reporter.clone(),
            )?;
            previewer = Some(reading.previewer());
            let pipeline = DictationPipeline::start(
                DictationParts {
                    microphone: Box::new(RecorderMicrophone::new(
                        recorder.clone(),
                        microphone(Arc::clone(&settings)),
                        {
                            let over_apps = Arc::clone(&over_apps);
                            Arc::new(move |level| over_apps.level(level))
                        },
                        reporter.clone(),
                    )),
                    transcriber: Box::new(ChosenModel(Arc::clone(&dictation))),
                    inserter: system.text_inserter(),
                    options: {
                        let settings = Arc::clone(&settings);
                        let assistance = Arc::clone(&assistance);
                        let is_asked = Arc::clone(&is_tidy_asked);
                        Box::new(move || {
                            let settings = settings.current().settings;
                            let is_asked = is_asked.load(Ordering::Relaxed);
                            let tidy = assistance.for_dictation(&settings, is_asked);
                            dictation::options(settings.dictation, tidy)
                        })
                    },
                    on_dictated: on_dictated(app.handle().clone()),
                },
                reporter,
            )?;
            let dictation = WarmUp {
                pipeline,
                engine: Arc::clone(&dictation),
            };
            Ok((dictation, reading))
        },
    )?;
    let previewer = previewer.ok_or("the reading did not start")?;

    let sounds = Mutex::new(Sounds::start(player.clone())?);
    app.manage(AppState {
        settings,
        core: coordinator.handle(),
        coordinator: Mutex::new(Some(coordinator)),
        history,
        models,
        voices,
        dictation,
        files,
        previewer,
        player,
        recorder,
        replay,
        over_apps,
        system,
        assistance,
        sounds,
        feedbacks: Feedbacks::new(&data),
        is_tidy_asked,
    });
    in_background(app.handle().clone(), data)?;
    Ok(())
}

/// The program that turns words into sounds. It is GPL, so it stays outside of this one.
fn espeak(app: &App) -> Result<EspeakFiles, Box<dyn std::error::Error>> {
    let folder = match std::env::var_os("AUDIE_ESPEAK") {
        Some(folder) if cfg!(debug_assertions) => PathBuf::from(folder),
        _ => app.path().resource_dir()?.join("espeak-ng"),
    };
    Ok(EspeakFiles {
        program: folder.join(format!("espeak-ng{}", std::env::consts::EXE_SUFFIX)),
        data: folder.join("espeak-ng-data"),
    })
}

fn reading_options(
    settings: Arc<SettingsStore>,
    voices: Arc<Voices>,
    assistance: Arc<Assistance>,
) -> Box<dyn Fn() -> ReadingOptions + Send> {
    Box::new(move || {
        let settings = settings.current().settings;
        let own = own_language(&settings);
        let rewrite = assistance.for_reading(&settings);
        let reading = settings.reading;
        ReadingOptions {
            voices: voices_to_read(&voices.installed(), &reading.voices, &own),
            speed: Speed(reading.speed),
            normalize: reading.spell_out,
            dictionary: reading
                .dictionary
                .into_iter()
                .map(|entry| PronunciationRule {
                    id: entry.term.clone(),
                    term: entry.term,
                    replacement: entry.replacement,
                    case_sensitive: entry.case_sensitive,
                    enabled: entry.enabled,
                })
                .collect(),
            rewrite,
            output: reading.output_device.map(audie_audio::DeviceId::new),
        }
    })
}

fn microphone(settings: Arc<SettingsStore>) -> Box<dyn Fn() -> MicrophonePreference + Send> {
    Box::new(
        move || match settings.current().settings.dictation.microphone {
            Some(id) => MicrophonePreference::Device(audie_audio::DeviceId::new(id)),
            None => MicrophonePreference::Automatic,
        },
    )
}

fn on_read(app: AppHandle) -> audie_core::OnRead {
    Box::new(move |read| {
        let state = app.state::<AppState>();
        let settings = state.settings.current().settings;
        history::keep_reading(state.history().ok()?, &settings, read, on_history(&app))
    })
}

fn on_dictated(app: AppHandle) -> audie_core::OnDictated {
    Box::new(move |dictated, recording| {
        let state = app.state::<AppState>();
        if !dictated.text.is_blank() {
            state.over_apps.dictated(&dictated.text);
        }
        let settings = state.settings.current().settings;
        if let Ok(history) = state.history() {
            history::keep_dictation(history, &settings, dictated, recording, on_history(&app));
        }
    })
}

fn on_history(app: &AppHandle) -> impl Fn() + Send + 'static {
    let app = app.clone();
    move || commands::announce(&app, Topic::History)
}

fn on_models_changed(app: AppHandle) -> crate::models::OnChange {
    Arc::new(move |came_or_went| {
        commands::announce(&app, Topic::Models);
        if came_or_went && let Some(state) = app.try_state::<AppState>() {
            state.voices.refresh();
            commands::announce(&app, Topic::Voices);
        }
    })
}

/// Runs on the session thread. Menus and shortcuts belong to the main one.
fn on_status(app: &AppHandle, status: &AppStatus) {
    commands::announce(app, Topic::Status);
    let activity = status.activity;
    // Not there yet while the app starts.
    if let Some(state) = app.try_state::<AppState>() {
        let settings = state.settings.current().settings;
        state.sounds().follow(activity, &settings);
        state.feedbacks.follow(status);
    }
    let on_main = app.clone();
    if let Err(error) = app.run_on_main_thread(move || {
        shortcuts::follow(&on_main, activity);
        tray::follow(&on_main, activity);
    }) {
        tracing::warn!(%error, "could not reach the main thread");
    }
}

/// How often the permissions are looked at while the window is open. The system does not tell when
/// the person answers.
const LOOK: Duration = Duration::from_secs(2);
const CHORES: Duration = Duration::from_secs(60);

fn in_background(app: AppHandle, data: PathBuf) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("chores".to_owned())
        .spawn(move || {
            let state = app.state::<AppState>();
            if let Ok(history) = state.history()
                && old_version::bring_history(&data, history)
            {
                commands::announce(&app, Topic::History);
            }
            if old_version::was_here(&data) {
                state.models.adopt_old();
            }
            state.voices.refresh();
            let mut last: Option<Instant> = None;
            loop {
                if last.is_none_or(|last| last.elapsed() >= CHORES) {
                    last = Some(Instant::now());
                    state.voices.end_idle();
                    state.dictation.end_idle();
                    trim_history(&app);
                }
                if windows::is_open(&app) {
                    permissions::refresh(&app);
                }
                std::thread::sleep(LOOK);
            }
        })?;
    Ok(())
}

pub(crate) fn trim_history(app: &AppHandle) {
    let state = app.state::<AppState>();
    let keep = state.settings.current().settings.history.keep;
    if let Ok(history) = state.history()
        && history::trim(history, keep)
    {
        commands::announce(app, Topic::History);
    }
}
