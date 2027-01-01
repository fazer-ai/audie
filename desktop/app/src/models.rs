//! The models on this computer: what the window shows of them, and the jobs that fetch them.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use audie_contract::{AppError, Model, ModelKind, ModelState};
use audie_model_store::{
    DICTATION, HttpOptions, ModelStore, PICTURES, READING, RETIRED, StoreError, StoreOptions,
    audie_catalog,
};

use crate::system;

/// The model in the place of the retired ones.
const REPLACEMENT: &str = "kokoro";

/// The folder with an empty file for each model the person deleted. Nothing brings those back but the
/// person: not the copies of an older version, nor the place they had taken of a retired one.
const DELETED: &str = ".deleted";

/// Called when what the window shows changed, with whether a model came or went.
pub(crate) type OnChange = Arc<dyn Fn(bool) + Send + Sync>;

pub(crate) struct Models {
    store: Arc<ModelStore>,
    root: PathBuf,
    shown: Arc<Shown>,
}

/// What each model looked like the last time the window was told.
struct Shown {
    states: Mutex<HashMap<String, ModelState>>,
    /// Why the last download of a model failed, until the next one.
    failures: Mutex<HashMap<String, AppError>>,
    on_change: OnChange,
}

impl Shown {
    /// The store tells every few kilobytes, and the window only cares about whole percents.
    fn update(&self, id: &str, state: ModelState) {
        let before = lock(&self.states).insert(id.to_owned(), state.clone());
        if before.as_ref() == Some(&state) {
            return;
        }
        let came_or_went = state == ModelState::Installed || before == Some(ModelState::Installed);
        (self.on_change)(came_or_went);
    }

    fn state(&self, id: &str, state: audie_model_store::ModelState) -> ModelState {
        use audie_model_store::ModelState as Stored;
        match state {
            Stored::NotInstalled { .. } => ModelState::Available {
                error: lock(&self.failures).get(id).cloned(),
            },
            Stored::Damaged => ModelState::Available {
                error: Some(AppError::new("model_damaged")),
            },
            Stored::Downloading(progress) => ModelState::Downloading {
                percent: percent(progress.done, progress.total),
            },
            Stored::Verifying => ModelState::Verifying,
            Stored::Installed => ModelState::Installed,
        }
    }
}

impl Models {
    /// `old` is the folder where audie 0.4 kept its models, some of which are the same files.
    pub(crate) fn open(root: PathBuf, old: PathBuf, on_change: OnChange) -> Result<Self, AppError> {
        let shown = Arc::new(Shown {
            states: Mutex::default(),
            failures: Mutex::default(),
            on_change,
        });
        let folder = root.clone();
        let catalog = audie_catalog().map_err(|error| {
            tracing::error!(%error, "the catalog of models is wrong");
            AppError::new("unknown_model")
        })?;
        let mut options = StoreOptions::new(
            root,
            HttpOptions::new(concat!("audie/", env!("CARGO_PKG_VERSION"))),
        );
        options.look_in = vec![old];
        // Until the model in their place is here, the retired ones tell that it is missing.
        let is_missed = is_missed(&options.root);
        if !is_missed {
            options.retired = RETIRED.map(str::to_owned).to_vec();
        }
        let observer = Arc::clone(&shown);
        let store = ModelStore::open(
            catalog,
            options,
            Box::new(move |id, state| observer.update(id, observer.state(id, state))),
        )
        .map_err(|error| store_error(&error))?;
        let models = Self {
            store: Arc::new(store),
            root: folder,
            shown,
        };
        // The voice that left the app was the only one of many people, and reading would stop working.
        // Each start tries again, until it is here or the person does not want it.
        if is_missed && let Err(error) = models.download(REPLACEMENT) {
            tracing::error!(
                code = error.code,
                "the voice in the place of a retired one is not on its way"
            );
        }
        Ok(models)
    }

    /// `language` is the person's, which decides what is recommended.
    pub(crate) fn list(&self, language: &str) -> Vec<Model> {
        let catalog = self.store.catalog();
        catalog
            .models()
            .iter()
            .filter_map(|model| {
                let kind = match model.kind.as_str() {
                    DICTATION => ModelKind::Transcription,
                    READING => ModelKind::Voices,
                    PICTURES if system::READS_WITH_MODEL => ModelKind::Pictures,
                    _ => return None,
                };
                let bytes: u64 = model.files.iter().map(|file| file.size).sum();
                let state = self.store.state(&model.id).ok()?;
                let first = catalog.recommended(&model.kind, language);
                Some(Model {
                    id: model.id.clone(),
                    kind,
                    name: model.name.clone(),
                    languages: model.languages.clone(),
                    size_mb: u32::try_from(bytes.div_ceil(1_000_000)).unwrap_or(u32::MAX),
                    license: model.licence.id.clone(),
                    credit: model.licence.credit.clone(),
                    recommended: first.is_some_and(|first| first.id == model.id),
                    state: self.shown.state(&model.id, state),
                })
            })
            .collect()
    }

    /// Starts the download and returns. The state tells the rest.
    pub(crate) fn download(&self, id: &str) -> Result<(), AppError> {
        self.store.state(id).map_err(|error| store_error(&error))?;
        lock(&self.shown.failures).remove(id);
        self.want_again(id);
        let store = Arc::clone(&self.store);
        let shown = Arc::clone(&self.shown);
        let id = id.to_owned();
        std::thread::Builder::new()
            .name("model-download".to_owned())
            .spawn(move || match store.install(&id) {
                Ok(()) => tracing::info!(id, "a model is installed"),
                Err(StoreError::Cancelled) => {}
                Err(error) => {
                    tracing::error!(%error, id, "a model was not installed");
                    lock(&shown.failures).insert(id.clone(), store_error(&error));
                    if let Ok(state) = store.state(&id) {
                        shown.update(&id, shown.state(&id, state));
                    }
                }
            })
            .map_err(|_| AppError::new("system_failed"))?;
        Ok(())
    }

    pub(crate) fn cancel(&self, id: &str) {
        self.note_deleted(id);
        self.store.cancel(id);
    }

    /// The engine that has the model loaded must let go of it first.
    pub(crate) fn remove(&self, id: &str) -> Result<(), AppError> {
        // First, so that an end in the middle does not bring it back.
        self.note_deleted(id);
        self.store.remove(id).map_err(|error| store_error(&error))
    }

    fn note_deleted(&self, id: &str) {
        if self.store.state(id).is_err() {
            return;
        }
        let folder = self.root.join(DELETED);
        let noted = fs::create_dir_all(&folder).and_then(|()| fs::write(folder.join(id), ""));
        if let Err(error) = noted {
            tracing::warn!(%error, id, "a deleted model may come back at the next start");
        }
    }

    /// The person asked for it back, so a download that is cut short goes on at the next start.
    fn want_again(&self, id: &str) {
        match fs::remove_file(self.root.join(DELETED).join(id)) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                tracing::warn!(%error, id, "a model that is wanted again is still noted as deleted");
            }
            _ => {}
        }
    }

    /// Brings in the models audie 0.4 had already downloaded, without the internet.
    pub(crate) fn adopt_old(&self) {
        for model in self.store.catalog().models() {
            if is_deleted(&self.root, &model.id) {
                continue;
            }
            match self.store.adopt(&model.id) {
                Ok(()) => tracing::info!(id = model.id, "a model came from the older version"),
                Err(StoreError::NotInstalled) => {}
                Err(error) => tracing::warn!(%error, id = model.id, "an old model did not come"),
            }
        }
    }

    pub(crate) fn installed_folder(&self, id: &str) -> Option<PathBuf> {
        self.store.installed_folder(id).ok()
    }

    /// Where the model that finds the text in a picture is.
    pub(crate) fn pictures_folder(&self) -> Option<PathBuf> {
        let models = self.store.catalog().models().iter();
        models
            .filter(|model| model.kind == PICTURES)
            .find_map(|model| self.installed_folder(&model.id))
    }

    /// The dictation model to use: the one that was chosen, or the first choice for the language.
    pub(crate) fn dictation_file(&self, chosen: Option<&str>, language: &str) -> Option<PathBuf> {
        let catalog = self.store.catalog();
        let model = chosen
            .and_then(|id| catalog.get(id))
            .filter(|model| model.kind == DICTATION)
            .or_else(|| catalog.recommended(DICTATION, language))
            .or_else(|| catalog.models().iter().find(|m| m.kind == DICTATION))?;
        let file = model.files.first()?;
        Some(self.installed_folder(&model.id)?.join(&file.name))
    }
}

/// Whether the model in the place of the retired ones has yet to come.
fn is_missed(root: &Path) -> bool {
    !root.join(REPLACEMENT).is_dir()
        && !is_deleted(root, REPLACEMENT)
        && RETIRED.iter().any(|id| root.join(id).is_dir())
}

fn is_deleted(root: &Path, id: &str) -> bool {
    root.join(DELETED).join(id).is_file()
}

fn store_error(error: &StoreError) -> AppError {
    AppError::new(error.code())
}

fn percent(done: u64, total: u64) -> u8 {
    let percent = done.saturating_mul(100).checked_div(total).unwrap_or(0);
    // The hundred is for the installed ones.
    u8::try_from(percent.min(99)).unwrap_or(99)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    #[test]
    fn a_download_in_progress_never_shows_a_hundred() {
        assert_eq!(percent(0, 0), 0);
        assert_eq!(percent(1, 3), 33);
        assert_eq!(percent(3, 3), 99);
    }

    fn models(root: &Path) -> Models {
        Models::open(root.join("new"), root.join("old"), Arc::new(|_| ())).unwrap()
    }

    #[test]
    fn a_model_the_person_deleted_or_cancelled_does_not_come_back_by_itself() {
        let gives_up: [fn(&Models); 2] = [
            |models| models.remove(REPLACEMENT).unwrap(),
            |models| models.cancel(REPLACEMENT),
        ];
        for (at, give_up) in gives_up.into_iter().enumerate() {
            let folder = format!("audie-deleted-{}-{at}", std::process::id());
            let folder = std::env::temp_dir().join(folder);
            let root = folder.join("new");
            let first = models(&folder);
            // As in the session that brought the replacement.
            let retired = RETIRED.map(|id| root.join(id));
            for folder in &retired {
                fs::create_dir_all(folder).unwrap();
            }
            assert!(is_missed(&root), "a download that failed is tried again");
            give_up(&first);
            assert!(!is_missed(&root));

            let next = models(&folder);
            assert!(retired.iter().all(|folder| !folder.exists()));
            next.adopt_old();
            let tried = lock(&next.shown.states);
            assert!(!tried.contains_key(REPLACEMENT));
            assert!(!tried.is_empty(), "the others still come");
            drop(tried);
            fs::remove_dir_all(&folder).unwrap();
        }
    }

    #[test]
    fn a_deleted_model_the_person_downloads_again_is_wanted_again() {
        let folder = std::env::temp_dir().join(format!("audie-wanted-{}", std::process::id()));
        let root = folder.join("new");
        let models = models(&folder);
        fs::create_dir_all(root.join(RETIRED[0])).unwrap();
        models.cancel(REPLACEMENT);
        assert!(!is_missed(&root));
        models.want_again(REPLACEMENT);
        assert!(is_missed(&root), "a download that is cut is tried again");
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_window_is_told_once_per_percent_and_when_a_model_comes_or_goes() {
        let told = Arc::new(AtomicUsize::new(0));
        let came_or_went = Arc::new(AtomicUsize::new(0));
        let shown = Shown {
            states: Mutex::default(),
            failures: Mutex::default(),
            on_change: {
                let (told, came_or_went) = (Arc::clone(&told), Arc::clone(&came_or_went));
                Arc::new(move |changed| {
                    told.fetch_add(1, Ordering::Relaxed);
                    came_or_went.fetch_add(usize::from(changed), Ordering::Relaxed);
                })
            },
        };
        let downloading = |percent| ModelState::Downloading { percent };
        for state in [
            downloading(1),
            downloading(1),
            downloading(2),
            ModelState::Installed,
            ModelState::Available { error: None },
        ] {
            shown.update("kokoro", state);
        }
        assert_eq!(told.load(Ordering::Relaxed), 4);
        assert_eq!(came_or_went.load(Ordering::Relaxed), 2);
    }
}
