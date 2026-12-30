//! Files to transcribe: picking them, and what they become in the history.

use std::path::PathBuf;
use std::sync::Arc;

use audie_contract::{AppError, Topic};
use audie_core::{Dictated, FileDraft, FileParts, Files};
use audie_history::SoundDraft;
use audie_settings::SettingsStore;
use audie_speech::TRANSCRIPTION_RATE;
use tauri::{AppHandle, Manager as _, WebviewWindow};
use tauri_plugin_dialog::DialogExt as _;

use crate::dictation::{self, ChosenModel, DictationEngine};
use crate::native_text::NativeText;
use crate::state::AppState;
use crate::{commands, history};

pub(crate) fn start(
    app: &AppHandle,
    engine: Arc<DictationEngine>,
    settings: Arc<SettingsStore>,
) -> std::io::Result<Files> {
    Files::start(FileParts {
        transcriber: Box::new(ChosenModel(engine)),
        options: Box::new(move || dictation::options(settings.current().settings.dictation, None)),
        draft: {
            let app = app.clone();
            Box::new(move || Box::new(Draft::start(app.clone())))
        },
        on_failed: {
            let app = app.clone();
            Box::new(move |error| {
                let state = app.state::<AppState>();
                state.feedbacks().note(&format!("file.{}", error.code));
            })
        },
        on_changed: {
            let app = app.clone();
            Box::new(move || commands::announce(&app, Topic::Files))
        },
    })
}

/// Asks for files with the dialog of the system. Empty when the person gives up.
pub(crate) fn pick(window: &WebviewWindow, texts: &NativeText) -> Vec<PathBuf> {
    let mut extensions: Vec<String> = Vec::new();
    for extension in audie_media::EXTENSIONS {
        extensions.push((*extension).to_owned());
        // The dialog of Ubuntu tells one from the other.
        if cfg!(target_os = "linux") {
            extensions.push(extension.to_uppercase());
        }
    }
    let extensions: Vec<&str> = extensions.iter().map(String::as_str).collect();
    let picked = window
        .dialog()
        .file()
        .set_parent(window)
        .set_title(texts.choose_files())
        .add_filter(texts.audio_and_video(), &extensions)
        .blocking_pick_files();
    let paths = picked.unwrap_or_default().into_iter();
    paths.filter_map(|path| path.into_path().ok()).collect()
}

/// A file on its way to the history, which has the text even when the person does not keep dictations:
/// there is no other place for it.
struct Draft {
    app: AppHandle,
    /// None when the person does not keep sounds, or it could not be written. The text is worth more.
    sound: Option<SoundDraft>,
}

impl Draft {
    fn start(app: AppHandle) -> Self {
        let state = app.state::<AppState>();
        let sound = match state.history() {
            Ok(history) if state.settings().current().settings.history.keep_audio => {
                SoundDraft::start(history, TRANSCRIPTION_RATE)
                    .inspect_err(|error| tracing::error!(%error, "no sound for a file"))
                    .ok()
            }
            _ => None,
        };
        Self { app, sound }
    }
}

impl FileDraft for Draft {
    fn push(&mut self, pcm: &[f32]) {
        if let Some(sound) = &mut self.sound
            && let Err(error) = sound.push(pcm)
        {
            tracing::error!(%error, "the sound of a file was not kept");
            self.sound = None;
        }
    }

    fn keep(self: Box<Self>, name: String, dictated: Dictated) -> Result<(), AppError> {
        let state = self.app.state::<AppState>();
        // It takes long, and the person may have changed their mind since.
        let is_kept = state.settings().current().settings.history.keep_audio;
        let sound = self.sound.filter(|_| is_kept);
        history::add_file(state.history()?, name, dictated, sound)?;
        commands::announce(&self.app, Topic::History);
        Ok(())
    }
}
