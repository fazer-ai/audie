use std::path::Path;

use zbus::Connection;

use super::accelerator::Accelerator;
use super::custom::Ours;
use super::{Action, Bound, Shortcut, ShortcutError, ShortcutEvent};
use crate::session::ShortcutRoute;
use crate::sys::gsettings::Gsettings;
use crate::sys::{shell, shortcuts};

impl ShortcutRoute {
    /// Asks the desktop, so it takes a moment.
    #[must_use]
    pub fn detect() -> Self {
        let gnome = shell::gnome();
        Self::of(gnome.version.as_deref(), gnome.has_shortcuts_portal)
    }
}

/// Shortcuts bound through the portal, until this is dropped.
pub struct PortalShortcuts {
    /// `None` only while it is dropped.
    connection: Option<Connection>,
    bound: Vec<Bound>,
}

impl PortalShortcuts {
    /// Waits for the person to answer, the first time and when the shortcuts change. `app_id` has to
    /// be the name of the app's `.desktop` file. The keys are a suggestion: the ones the person
    /// chose before stay. `on_event` runs on a thread of its own, and is told once of keys that stay
    /// down.
    pub fn bind(
        app_id: &str,
        shortcuts: &[Shortcut],
        on_event: impl FnMut(ShortcutEvent) + Send + 'static,
    ) -> Result<Self, ShortcutError> {
        let (connection, bound) = shortcuts::bind(app_id, shortcuts, on_event)?;
        Ok(Self {
            connection: Some(connection),
            bound,
        })
    }

    /// What the system took, which can be less than was asked for.
    #[must_use]
    pub fn bound(&self) -> &[Bound] {
        &self.bound
    }
}

impl Drop for PortalShortcuts {
    fn drop(&mut self) {
        if let Some(connection) = self.connection.take() {
            shortcuts::release(connection);
        }
    }
}

/// Custom shortcuts of GNOME that run this app with an argument ([`Action::argument`]). They are
/// settings of the person's desktop and stay after the app closes, so they are made and removed only
/// when the person asks.
pub struct CustomShortcuts {
    app_id: String,
    program: String,
}

impl CustomShortcuts {
    /// `program` is the path of the app. `None` when it is not text, which GNOME cannot keep.
    #[must_use]
    pub fn new(app_id: &str, program: &Path) -> Option<Self> {
        Some(Self {
            app_id: app_id.to_owned(),
            program: program.to_str()?.to_owned(),
        })
    }

    /// Makes the shortcut, or changes the one there is.
    pub fn set(&self, shortcut: &Shortcut) -> Result<(), ShortcutError> {
        self.ours().set(&Gsettings, shortcut)
    }

    /// Does nothing when there is none.
    pub fn remove(&self, action: Action) -> Result<(), ShortcutError> {
        self.ours().remove(&Gsettings, action)
    }

    /// The keys it has now, which the person can change in the settings of GNOME.
    pub fn keys(&self, action: Action) -> Result<Option<Accelerator>, ShortcutError> {
        self.ours().keys(&Gsettings, action)
    }

    fn ours(&self) -> Ours<'_> {
        Ours {
            app_id: &self.app_id,
            program: &self.program,
        }
    }
}
