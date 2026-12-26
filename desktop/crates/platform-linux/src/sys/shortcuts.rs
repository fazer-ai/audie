//! The GlobalShortcuts portal.

use std::thread;
use std::time::Instant;

use ashpd::desktop::global_shortcuts::{GlobalShortcuts, NewShortcut};
use futures_lite::{StreamExt as _, stream};
use zbus::Connection;

use super::portal;
use crate::shortcuts::held::Held;
use crate::shortcuts::{Action, Bound, Shortcut, ShortcutError, ShortcutEvent};

/// Binds the shortcuts, and returns once the person has answered. The events come on a thread of
/// their own, until the connection is closed.
pub(crate) fn bind(
    app_id: &str,
    shortcuts: &[Shortcut],
    mut on_event: impl FnMut(ShortcutEvent) + Send + 'static,
) -> Result<(Connection, Vec<Bound>), ShortcutError> {
    let wanted: Vec<NewShortcut> = shortcuts
        .iter()
        .map(|shortcut| {
            NewShortcut::new(shortcut.action.id(), &shortcut.label)
                .preferred_trigger(shortcut.keys.to_portal().as_str())
        })
        .collect();
    zbus::block_on(async {
        let connection = portal::connect(app_id).await?;
        let portal = GlobalShortcuts::with_connection(connection.clone()).await?;
        let session = portal.create_session(Default::default()).await?;
        let pressed = portal.receive_activated().await?;
        let released = portal.receive_deactivated().await?;
        let bound = portal
            .bind_shortcuts(&session, &wanted, None, Default::default())
            .await?
            .response()?;
        let mut events = stream::or(
            pressed.map(|event| (event.shortcut_id().to_owned(), true)),
            released.map(|event| (event.shortcut_id().to_owned(), false)),
        );
        thread::Builder::new()
            .name("audie-shortcuts".to_owned())
            .spawn(move || {
                // The shortcuts last as long as the session.
                let _session = session;
                let mut held = Held::default();
                zbus::block_on(async {
                    while let Some((id, pressed)) = events.next().await {
                        let Some(action) = Action::from_id(&id) else {
                            continue;
                        };
                        let event = ShortcutEvent { action, pressed };
                        if held.changes(event, Instant::now()) {
                            on_event(event);
                        }
                    }
                });
            })
            .map_err(ashpd::Error::IO)?;
        let bound = bound
            .shortcuts()
            .iter()
            .filter_map(|shortcut| {
                let action = Action::from_id(shortcut.id())?;
                Some(Bound::told(action, shortcut.trigger_description()))
            })
            .collect();
        Ok((connection, bound))
    })
    .map_err(|error| match error {
        // GNOME says "other" when the person cancels.
        ashpd::Error::Response(_) => ShortcutError::Refused,
        error => ShortcutError::Failed {
            detail: error.to_string(),
        },
    })
}

pub(crate) fn release(connection: Connection) {
    if let Err(error) = zbus::block_on(connection.close()) {
        tracing::debug!(%error, "the shortcuts were already gone");
    }
}
