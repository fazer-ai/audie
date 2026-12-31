//! The settings file.
//!
//! One JSON file, written whole to a temporary file beside it and renamed over, so a crash or a full
//! disk never leaves half a file. The previous version stays as `settings.json.bak`: a file that does
//! not parse is moved aside for inspection and the copy is used.
//!
//! The file belongs to the user, who may edit it by hand. Unknown fields survive a save, so going
//! back to an older version of the app does not lose what a newer one wrote.

use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use audie_contract::{
    MAX_SPEED, MAX_WAIT, MIN_SPEED, MIN_WAIT, Settings, SettingsDocument, speed_from_voice,
};
use serde_json::{Map, Value};

/// From 2 on, 1x is 250 words a minute, and not the voice's own speed.
const FORMAT_VERSION: u64 = 2;
const VERSION_FIELD: &str = "version";

#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    /// Somebody else saved since this copy was read.
    #[error("the settings changed since they were read")]
    Changed { current: Box<SettingsDocument> },
    #[error("a value is out of range: {field}")]
    Invalid { field: &'static str },
    #[error("could not write the settings")]
    Write(#[source] io::Error),
    #[error("could not serialize the settings")]
    Serialize(#[from] serde_json::Error),
}

/// Where the settings that are in use came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    New,
    File,
    /// The file was damaged and the copy of the previous one was used.
    Backup,
    /// Both were damaged. They were moved aside and the defaults are in use.
    Reset,
}

pub struct SettingsStore {
    path: PathBuf,
    origin: Origin,
    state: Mutex<State>,
}

struct State {
    document: SettingsDocument,
    /// The file as read, with the fields this version does not know.
    raw: Map<String, Value>,
}

impl SettingsStore {
    /// Reads the file. It never fails: an app that does not open because of its settings is worse
    /// than one that opens with the defaults and says so.
    #[must_use]
    pub fn open(path: PathBuf) -> Self {
        let (raw, origin) = read_any(&path);
        let settings = sanitize(from_raw(&raw).unwrap_or_default());
        Self {
            path,
            origin,
            state: Mutex::new(State {
                document: SettingsDocument {
                    revision: 0,
                    settings,
                },
                raw,
            }),
        }
    }

    #[must_use]
    pub fn origin(&self) -> Origin {
        self.origin
    }

    #[must_use]
    pub fn current(&self) -> SettingsDocument {
        self.lock().document.clone()
    }

    /// Saves settings that were read at `revision`.
    pub fn save(&self, next: SettingsDocument) -> Result<SettingsDocument, SettingsError> {
        let mut state = self.lock();
        if next.revision != state.document.revision {
            return Err(SettingsError::Changed {
                current: Box::new(state.document.clone()),
            });
        }
        validate(&next.settings)?;
        Self::store(&self.path, &mut state, next.settings)
    }

    /// Changes one thing, whatever the revision: for the app itself, which holds no old copy.
    pub fn update(
        &self,
        change: impl FnOnce(&mut Settings),
    ) -> Result<SettingsDocument, SettingsError> {
        let mut state = self.lock();
        let mut settings = state.document.settings.clone();
        change(&mut settings);
        validate(&settings)?;
        Self::store(&self.path, &mut state, settings)
    }

    fn store(
        path: &Path,
        state: &mut State,
        settings: Settings,
    ) -> Result<SettingsDocument, SettingsError> {
        let mut raw = state.raw.clone();
        merge(&mut raw, serde_json::to_value(&settings)?);
        let version = raw
            .get(VERSION_FIELD)
            .and_then(Value::as_u64)
            .map_or(FORMAT_VERSION, |found| found.max(FORMAT_VERSION));
        raw.insert(VERSION_FIELD.to_owned(), version.into());
        write_atomic(path, &serde_json::to_vec_pretty(&raw)?).map_err(SettingsError::Write)?;
        state.raw = raw;
        state.document = SettingsDocument {
            revision: state.document.revision.wrapping_add(1),
            settings,
        };
        Ok(state.document.clone())
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // The state is replaced in one step after the write, so a panic cannot leave it half done.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn from_raw(raw: &Map<String, Value>) -> Option<Settings> {
    serde_json::from_value(Value::Object(raw.clone())).ok()
}

/// A file counts as read when it is an object this version can use. A value of the wrong type makes
/// it damaged, or one bad field would silently reset the others.
fn read_one(path: &Path) -> io::Result<Option<Map<String, Value>>> {
    let bytes = fs::read(path)?;
    let Ok(Value::Object(raw)) = serde_json::from_slice(&bytes) else {
        return Ok(None);
    };
    Ok(from_raw(&raw).map(|_| upgrade(raw)))
}

/// The file only changes at the next save, and until then this gives the same every time.
fn upgrade(mut raw: Map<String, Value>) -> Map<String, Value> {
    if raw.get(VERSION_FIELD).and_then(Value::as_u64).unwrap_or(1) < 2
        && let Some(speed) = raw.get_mut("reading").and_then(|r| r.get_mut("speed"))
        && let Some(percent) = speed.as_f64()
    {
        *speed = speed_from_voice(percent).into();
    }
    raw
}

fn read_any(path: &Path) -> (Map<String, Value>, Origin) {
    match read_one(path) {
        Ok(Some(raw)) => return (raw, Origin::File),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return match read_one(&backup_path(path)) {
                Ok(Some(raw)) => (raw, Origin::Backup),
                _ => (Map::new(), Origin::New),
            };
        }
        Ok(None) => set_aside(path),
        Err(error) => tracing::error!(%error, "could not read the settings"),
    }
    match read_one(&backup_path(path)) {
        Ok(Some(raw)) => (raw, Origin::Backup),
        _ => (Map::new(), Origin::Reset),
    }
}

fn set_aside(path: &Path) {
    let damaged = with_suffix(path, ".damaged");
    if let Err(error) = fs::rename(path, damaged) {
        tracing::error!(%error, "could not move the damaged settings aside");
    }
}

fn backup_path(path: &Path) -> PathBuf {
    with_suffix(path, ".bak")
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let folder = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(folder)?;
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    let copied = match fs::copy(path, backup_path(path)) {
        // The first save has nothing before it, so it is its own copy.
        Err(error) if error.kind() == io::ErrorKind::NotFound && !backup_path(path).exists() => {
            fs::copy(file.path(), backup_path(path))
        }
        copied => copied,
    };
    match copied {
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        // The copy is a second chance, not a condition to save.
        Err(error) => tracing::warn!(%error, "could not keep a copy of the settings"),
    }
    file.persist(path).map_err(|error| error.error)?;
    Ok(())
}

/// Writes `new` over `old`, keeping what `old` has and `new` does not know. Lists and the maps whose
/// keys are data are replaced, or an entry could never be removed.
fn merge(old: &mut Map<String, Value>, new: Value) {
    let Value::Object(new) = new else { return };
    for (key, value) in new {
        match (old.get_mut(&key), value) {
            (Some(Value::Object(old)), value @ Value::Object(_)) if key != "voices" => {
                merge(old, value);
            }
            (_, value) => {
                old.insert(key, value);
            }
        }
    }
}

fn validate(settings: &Settings) -> Result<(), SettingsError> {
    if !(MIN_SPEED..=MAX_SPEED).contains(&settings.reading.speed) {
        return Err(SettingsError::Invalid {
            field: "reading.speed",
        });
    }
    if settings.reading.shortcut.trim().is_empty() {
        return Err(SettingsError::Invalid {
            field: "reading.shortcut",
        });
    }
    if settings.dictation.shortcut.trim().is_empty() {
        return Err(SettingsError::Invalid {
            field: "dictation.shortcut",
        });
    }
    if !(MIN_WAIT..=MAX_WAIT).contains(&settings.assistant.wait) {
        return Err(SettingsError::Invalid {
            field: "assistant.wait",
        });
    }
    Ok(())
}

/// Brings a file edited by hand back into range.
fn sanitize(mut settings: Settings) -> Settings {
    let defaults = Settings::default();
    settings.reading.speed = settings.reading.speed.clamp(MIN_SPEED, MAX_SPEED);
    settings.assistant.wait = settings.assistant.wait.clamp(MIN_WAIT, MAX_WAIT);
    if settings.reading.shortcut.trim().is_empty() {
        settings.reading.shortcut = defaults.reading.shortcut;
    }
    if settings.dictation.shortcut.trim().is_empty() {
        settings.dictation.shortcut = defaults.dictation.shortcut;
    }
    settings
}

#[cfg(test)]
mod tests;
