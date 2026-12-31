#[path = "linux/desktop_file.rs"]
mod desktop_file;

use std::io::{self, Write as _};
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::PathBuf;
use std::sync::Arc;

use audie_contract::Access;
use audie_inplace::{HighlightOptions, InPlaceHighlight};
pub(crate) use audie_inplace_linux::{Highlight as Marks, capability};
use audie_overlay::{BarWindow, PointerEvent};
use audie_platform::{
    NoScreenReader, Permission, Permissions, PlatformError, ScreenReader, SelectionReader,
    TextInserter,
};
use audie_platform_linux::{Consent, ConsentStore, LinuxBar, LinuxPlatform};
use tauri::{AppHandle, Manager as _};

/// Whether a part of the screen can be read.
pub(crate) const READS_SCREEN: bool = false;

pub(crate) struct System(LinuxPlatform);

impl System {
    pub(crate) fn new(app: &AppHandle) -> Self {
        if let Some(program) = program() {
            let name = app.config().product_name.as_deref().unwrap_or("audie");
            desktop_file::ensure(&app.config().identifier, name, &program);
        }
        let consent = Answer(app.path().app_config_dir().ok().map(|to| to.join("typing")));
        Self(LinuxPlatform::new(
            &app.config().identifier,
            Arc::new(consent),
        ))
    }

    pub(crate) fn selection_reader(&self) -> Box<dyn SelectionReader> {
        Box::new(self.0.selection_reader())
    }

    #[allow(clippy::unused_self, reason = "the same call on every system")]
    pub(crate) fn screen_reader(&self) -> Box<dyn ScreenReader> {
        Box::new(NoScreenReader)
    }

    pub(crate) fn text_inserter(&self) -> Box<dyn TextInserter> {
        Box::new(self.0.text_inserter())
    }

    pub(crate) fn permissions(&self) -> impl Permissions {
        self.0.permissions()
    }

    /// Gives the clipboard back before the app ends.
    pub(crate) fn close(&self) {
        self.0.close();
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
