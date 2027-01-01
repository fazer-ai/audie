use std::io;
use std::sync::Arc;

use audie_contract::Access;
use audie_guide::{Kind, Request};
use audie_inplace::{HighlightOptions, InPlaceHighlight};
pub(crate) use audie_inplace_macos::{Highlight as Marks, capability};
use audie_overlay::{BarWindow, PointerEvent};
use audie_platform::{
    Permission, Permissions, PlatformError, ScreenReader, SelectionReader, TextInserter,
};
use audie_platform_macos::{MacPermissions, MacPlatform, MacScreenReader};
use objc2::MainThreadMarker;
use tauri::{AppHandle, Manager as _};

use crate::models::Models;
use crate::native_text::NativeText;
use crate::state::AppState;
use crate::{permissions, windows};

/// Whether the text of a picture comes from a model of the app. The system has its own.
pub(crate) const READS_WITH_MODEL: bool = false;

pub(crate) struct System(MacPlatform);

impl System {
    pub(crate) fn new(_: &AppHandle) -> Self {
        // Who allowed it is who uses it.
        if MacPermissions.screen() == audie_platform::Access::Full {
            MacScreenReader::warm_up();
        }
        Self(MacPlatform::new())
    }

    pub(crate) fn selection_reader(&self) -> Box<dyn SelectionReader> {
        Box::new(self.0.selection_reader())
    }

    #[allow(clippy::unused_self, reason = "the same call on every system")]
    pub(crate) fn screen_reader(&self, _: &Arc<Models>) -> Box<dyn ScreenReader> {
        Box::new(MacScreenReader)
    }

    pub(crate) fn text_inserter(&self) -> Box<dyn TextInserter> {
        Box::new(self.0.text_inserter())
    }

    #[allow(clippy::unused_self, reason = "the same call on every system")]
    pub(crate) fn permissions(&self) -> impl Permissions {
        MacPermissions
    }

    /// Gives the clipboard back before the app ends.
    pub(crate) fn close(&self) {
        self.0.close();
    }
}

pub(crate) fn start_marks(
    options: HighlightOptions,
    on_change: impl FnMut(InPlaceHighlight) + Send + 'static,
) -> io::Result<Marks> {
    audie_inplace_macos::start(options, on_change)
}

pub(crate) fn open_bar(
    on_pointer: impl Fn(PointerEvent) + Send + Sync + 'static,
) -> Result<Box<dyn BarWindow>, PlatformError> {
    let bar = audie_overlay_macos::MacBar::new(on_pointer);
    Ok(Box::new(bar))
}

pub(crate) use audie_platform_macos::is_intel_on_apple;

/// Only Ubuntu has a switch for the apps to say what is in them.
pub(crate) fn support() -> Access {
    Access::NotNeeded
}

pub(crate) fn allow_support() {}

pub(crate) fn reduced_motion() -> bool {
    audie_platform_macos::reduced_motion()
}

/// Walks the person through the settings, which are being opened.
pub(crate) fn guide(app: &AppHandle, permission: Permission) {
    let on_main = app.clone();
    let started = app.run_on_main_thread(move || {
        if let Some(main) = MainThreadMarker::new() {
            audie_guide::start(request(on_main, permission), main);
        }
    });
    if let Err(error) = started {
        tracing::warn!(%error, "could not reach the main thread");
    }
}

fn request(app: AppHandle, permission: Permission) -> Request {
    let language = app
        .state::<AppState>()
        .settings()
        .current()
        .settings
        .language;
    let texts = NativeText::new(language);
    let name = app.package_info().name.clone();
    Request {
        kind: match permission {
            Permission::Microphone => Kind::Microphone,
            Permission::Screen => Kind::Screen,
            Permission::Accessibility if MacPermissions.is_by_app() => Kind::AccessibilityByApp,
            Permission::Accessibility => Kind::Accessibility,
        },
        words: Box::new(move |line| texts.guide(line, &name)),
        access: Box::new(move || match permission {
            Permission::Accessibility => MacPermissions.accessibility(),
            Permission::Microphone => MacPermissions.microphone(),
            Permission::Screen => MacPermissions.screen(),
        }),
        on_given: Box::new(move |_| {
            permissions::refresh(&app);
            windows::open_settings(&app);
        }),
    }
}

/// Whether a part of the screen can be read.
pub(crate) fn reads_screen() -> bool {
    true
}

/// The same, without waiting for an answer.
pub(crate) fn reads_screen_so_far() -> bool {
    true
}

/// Only GNOME keeps a refusal that this app can undo.
pub(crate) fn ask_about_screen_again(_: &AppHandle) -> Result<(), PlatformError> {
    Err(PlatformError::Unsupported)
}
