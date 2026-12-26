//! What kind of session this is, and what works in it.

use audie_inplace::gnome::xwayland_takes_windows;

/// Which display server the apps talk to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Session {
    Wayland,
    X11,
}

impl Session {
    /// From `XDG_SESSION_TYPE` and `WAYLAND_DISPLAY`. The first is missing when the app was not
    /// started by the desktop.
    pub(crate) fn of(session_type: Option<&str>, wayland_display: Option<&str>) -> Self {
        let wayland = match session_type {
            Some(kind) if kind.eq_ignore_ascii_case("wayland") => true,
            Some(kind) if kind.eq_ignore_ascii_case("x11") => false,
            Some(_) | None => wayland_display.is_some_and(|display| !display.is_empty()),
        };
        if wayland { Self::Wayland } else { Self::X11 }
    }
}

/// How the global shortcuts work here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutRoute {
    /// The desktop portal, which says when the keys go down and when they go up:
    /// [`PortalShortcuts`](crate::PortalShortcuts).
    Portal,
    /// A custom shortcut of GNOME that runs a command when the keys go down, and says nothing when
    /// they go up: [`CustomShortcuts`](crate::CustomShortcuts). Holding a key to dictate does not
    /// work.
    Command,
}

/// The portal is there since GNOME 48, where binding shortcuts through it is broken.
const PORTAL_SINCE: u32 = 49;

impl ShortcutRoute {
    pub(crate) fn of(shell_version: Option<&str>, has_portal: bool) -> Self {
        let major = shell_version
            .and_then(|version| version.split('.').next())
            .and_then(|major| major.parse::<u32>().ok());
        if has_portal && major.is_some_and(|major| major >= PORTAL_SINCE) {
            Self::Portal
        } else {
            Self::Command
        }
    }
}

/// The X server of a whole session has other versions, and not the bug of XWayland.
pub(crate) fn may_map_windows(session: Session, release: u32) -> bool {
    session == Session::X11 || xwayland_takes_windows(release)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_session_type_is_believed_before_the_display() {
        assert_eq!(Session::of(Some("wayland"), None), Session::Wayland);
        assert_eq!(Session::of(Some("x11"), Some("wayland-0")), Session::X11);
        assert_eq!(
            Session::of(Some("tty"), Some("wayland-0")),
            Session::Wayland
        );
        assert_eq!(Session::of(None, Some("wayland-0")), Session::Wayland);
        assert_eq!(Session::of(None, Some("")), Session::X11);
        assert_eq!(Session::of(None, None), Session::X11);
    }

    #[test]
    fn the_portal_is_used_only_where_binding_works() {
        for (version, has_portal, expected) in [
            (Some("50.1"), true, ShortcutRoute::Portal),
            (Some("49.beta"), true, ShortcutRoute::Portal),
            (Some("48.2"), true, ShortcutRoute::Command),
            (Some("46.0"), false, ShortcutRoute::Command),
            (Some("50.1"), false, ShortcutRoute::Command),
            (None, true, ShortcutRoute::Command),
        ] {
            assert_eq!(
                ShortcutRoute::of(version, has_portal),
                expected,
                "{version:?}"
            );
        }
    }

    #[test]
    fn the_xwayland_that_ends_the_desktop_gets_no_window() {
        assert!(!may_map_windows(Session::Wayland, 12_401_010));
        assert!(may_map_windows(Session::X11, 12_401_010));
    }
}
