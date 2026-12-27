//! What the session says about GNOME.

use zbus::Connection;
use zbus::wire::OwnedVariant;

pub(crate) struct Gnome {
    pub(crate) version: Option<String>,
    pub(crate) has_shortcuts_portal: bool,
}

pub(crate) fn gnome() -> Gnome {
    zbus::block_on(async {
        let Ok(session) = Connection::session().await else {
            return Gnome {
                version: None,
                has_shortcuts_portal: false,
            };
        };
        let version = property(
            &session,
            ("org.gnome.Shell", "/org/gnome/Shell"),
            ("org.gnome.Shell", "ShellVersion"),
        );
        let portal = property(
            &session,
            (
                "org.freedesktop.portal.Desktop",
                "/org/freedesktop/portal/desktop",
            ),
            ("org.freedesktop.portal.GlobalShortcuts", "version"),
        );
        Gnome {
            version: version.await.and_then(|value| value.try_into().ok()),
            has_shortcuts_portal: portal.await.is_some(),
        }
    })
}

async fn property(
    session: &Connection,
    (service, path): (&str, &str),
    (interface, name): (&str, &str),
) -> Option<OwnedVariant> {
    session
        .call_method(
            Some(service),
            path,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(interface, name),
        )
        .await
        .ok()?
        .body()
        .deserialize()
        .ok()
}
