use std::io;

use audie_contract::Access;
use audie_inplace::{HighlightOptions, InPlaceHighlight};
pub(crate) use audie_inplace_windows::{Highlight as Marks, capability};
use audie_overlay::{BarWindow, PointerEvent};
use audie_platform::{
    Permission, Permissions, PlatformError, ScreenReader, SelectionReader, TextInserter,
};
use audie_platform_windows::{
    WindowsBar, WindowsPermissions, WindowsPlatform, WindowsScreenReader,
};
use tauri::AppHandle;

/// Whether a part of the screen can be read.
pub(crate) const READS_SCREEN: bool = true;

pub(crate) struct System(WindowsPlatform);

impl System {
    pub(crate) fn new(_: &AppHandle) -> Self {
        Self(WindowsPlatform::new())
    }

    pub(crate) fn selection_reader(&self) -> Box<dyn SelectionReader> {
        Box::new(self.0.selection_reader())
    }

    #[allow(clippy::unused_self, reason = "the same call on every system")]
    pub(crate) fn screen_reader(&self) -> Box<dyn ScreenReader> {
        Box::new(WindowsScreenReader)
    }

    pub(crate) fn text_inserter(&self) -> Box<dyn TextInserter> {
        Box::new(self.0.text_inserter())
    }

    #[allow(clippy::unused_self, reason = "the same call on every system")]
    pub(crate) fn permissions(&self) -> impl Permissions {
        WindowsPermissions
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
    audie_inplace_windows::start(options, on_change)
}

pub(crate) fn open_bar(
    on_pointer: impl Fn(PointerEvent) + Send + Sync + 'static,
) -> Result<Box<dyn BarWindow>, PlatformError> {
    WindowsBar::open(on_pointer).map(|bar| Box::new(bar) as _)
}

/// Only Ubuntu has a switch for the apps to say what is in them.
pub(crate) fn support() -> Access {
    Access::NotNeeded
}

pub(crate) fn allow_support() {}

pub(crate) fn reduced_motion() -> bool {
    audie_platform_windows::reduced_motion()
}

/// Only the settings of macOS take more than one step.
pub(crate) fn guide(_: &AppHandle, _: Permission) {}

/// Only a Mac runs a program made for another processor.
pub(crate) fn is_intel_on_apple() -> bool {
    false
}
