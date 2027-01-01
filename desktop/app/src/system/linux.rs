#[path = "linux/desktop_file.rs"]
mod desktop_file;

use std::io::{self, Write as _};
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use audie_contract::Access;
use audie_inplace::{HighlightOptions, InPlaceHighlight};
pub(crate) use audie_inplace_linux::{Highlight as Marks, capability};
use audie_overlay::{BarWindow, PointerEvent};
use audie_platform::{
    Permission, Permissions, PlatformError, ScreenReader, SelectionReader, TextInserter,
};
use audie_platform_linux::{
    Consent, ConsentStore, FindLines, LinuxBar, LinuxPlatform, LinuxScreenReader,
};
use audie_user_text::UserText;
use tauri::{AppHandle, Manager as _};

use crate::models::Models;
use crate::{tray, windows, workers};

/// Whether the text of a picture comes from a model of the app. Ubuntu has nothing that finds it.
pub(crate) const READS_WITH_MODEL: bool = true;

/// Set once: it does not change while the session lasts.
static READS_SCREEN: OnceLock<bool> = OnceLock::new();

pub(crate) struct System {
    platform: LinuxPlatform,
    app_id: String,
    app: AppHandle,
}

/// Opens the window for a refusal GNOME kept, since the button that asks again is there.
struct AskedReader {
    app: AppHandle,
    reader: LinuxScreenReader,
}

impl ScreenReader for AskedReader {
    fn read(
        &mut self,
        is_cancelled: &dyn Fn() -> bool,
        on_chosen: &dyn Fn(),
    ) -> Result<Option<UserText>, PlatformError> {
        if let Some(refusal) = audie_platform_linux::screen_refusal(&self.app.config().identifier) {
            windows::open_settings(&self.app);
            return Err(refusal);
        }
        self.reader.read(is_cancelled, on_chosen)
    }
}

impl System {
    pub(crate) fn new(app: &AppHandle) -> Self {
        if let Some(program) = program() {
            let name = app.config().product_name.as_deref().unwrap_or("audie");
            desktop_file::ensure(&app.config().identifier, name, &program);
        }
        let consent = Answer(app.path().app_config_dir().ok().map(|to| to.join("typing")));
        let app_id = app.config().identifier.clone();
        Self {
            platform: LinuxPlatform::new(&app_id, Arc::new(consent)),
            app_id,
            app: app.clone(),
        }
    }

    pub(crate) fn selection_reader(&self) -> Box<dyn SelectionReader> {
        Box::new(self.platform.selection_reader())
    }

    pub(crate) fn screen_reader(&self, models: &Arc<Models>) -> Box<dyn ScreenReader> {
        let models = Arc::clone(models);
        let find: FindLines = Box::new(move |picture, is_cancelled| {
            // Without it the person was taken to where it is downloaded.
            let folder = models.pictures_folder().ok_or(PlatformError::Failed {
                detail: "the model that reads pictures is not here".to_owned(),
            })?;
            workers::read_picture(&folder, picture, is_cancelled)
        });
        Box::new(AskedReader {
            app: self.app.clone(),
            reader: LinuxScreenReader::new(&self.app_id, find),
        })
    }

    pub(crate) fn text_inserter(&self) -> Box<dyn TextInserter> {
        Box::new(self.platform.text_inserter())
    }

    pub(crate) fn permissions(&self) -> impl Permissions {
        self.platform.permissions()
    }

    /// Gives the clipboard back before the app ends.
    pub(crate) fn close(&self) {
        self.platform.close();
    }
}

/// Where the app is, for others to run it. An AppImage runs from a folder that changes each time.
pub(crate) fn program() -> Option<PathBuf> {
    match std::env::var_os("APPIMAGE") {
        Some(path) if !path.is_empty() => Some(path.into()),
        _ => std::env::current_exe().ok(),
    }
}

/// What the person answered about typing, in a file only they can read: with the token in it, a
/// program could type as this app.
///
/// No file is a question not asked, and an empty one is a refusal.
struct Answer(Option<PathBuf>);

impl ConsentStore for Answer {
    fn load(&self) -> Consent {
        let Some(file) = &self.0 else {
            return Consent::NotAsked;
        };
        match std::fs::read_to_string(file) {
            Ok(token) if token.is_empty() => Consent::Denied,
            Ok(token) => Consent::Granted { token },
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound {
                    tracing::warn!(%error, "the answer about typing was not read");
                }
                Consent::NotAsked
            }
        }
    }

    fn save(&self, consent: &Consent) {
        let Some(file) = &self.0 else {
            return;
        };
        let saved = match consent {
            Consent::NotAsked => match std::fs::remove_file(file) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            },
            Consent::Denied => write(file, ""),
            Consent::Granted { token } => write(file, token),
        };
        if let Err(error) = saved {
            tracing::error!(%error, "the answer about typing was not kept");
        }
    }
}

fn write(file: &PathBuf, text: &str) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o600)
        .open(file)?
        .write_all(text.as_bytes())
}

pub(crate) fn start_marks(
    options: HighlightOptions,
    on_change: impl FnMut(InPlaceHighlight) + Send + 'static,
) -> io::Result<Marks> {
    audie_inplace_linux::start(options, on_change)
}

pub(crate) fn open_bar(
    on_pointer: impl Fn(PointerEvent) + Send + Sync + 'static,
) -> Result<Box<dyn BarWindow>, PlatformError> {
    LinuxBar::open(on_pointer).map(|bar| Box::new(bar) as _)
}

/// Whether the apps say what is in them, which a switch of Ubuntu decides.
pub(crate) fn support() -> Access {
    if audie_platform_linux::apps_describe_themselves() {
        Access::Full
    } else {
        Access::Denied
    }
}

pub(crate) fn allow_support() {
    if let Err(error) = audie_platform_linux::let_apps_describe_themselves() {
        tracing::error!(%error, "the accessibility of Ubuntu did not turn on");
    }
}

pub(crate) fn reduced_motion() -> bool {
    audie_platform_linux::reduced_motion()
}

/// Only the settings of macOS take more than one step.
pub(crate) fn guide(_: &AppHandle, _: Permission) {}

/// Only a Mac runs a program made for another processor.
pub(crate) fn is_intel_on_apple() -> bool {
    false
}

/// Whether a part of the screen can be read. The first time it asks GNOME, so it is not for the main
/// thread.
pub(crate) fn reads_screen() -> bool {
    *READS_SCREEN.get_or_init(audie_platform_linux::reads_screen)
}

/// The same, without waiting: no, for as long as GNOME has not answered.
pub(crate) fn reads_screen_so_far() -> bool {
    READS_SCREEN.get().copied().unwrap_or(false)
}

/// Undoes the refusal to see the screen, which other apps may share. Only for the button that says so.
pub(crate) fn ask_about_screen_again(app: &AppHandle) -> Result<(), PlatformError> {
    audie_platform_linux::ask_about_screen_again(&app.config().identifier)
}

/// The menu is made before GNOME answers, and again if it can have one more item.
pub(crate) fn look_at_screen(app: &AppHandle) {
    let app = app.clone();
    let look = move || {
        if reads_screen() {
            tray::refresh(&app);
        }
    };
    if let Err(error) = std::thread::Builder::new()
        .name("screen".to_owned())
        .spawn(look)
    {
        tracing::error!(%error, "nobody asks whether the screen can be read");
    }
}
