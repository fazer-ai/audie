//! What GNOME says of itself: its version, its monitors and its colors.

use std::collections::HashMap;

use audie_inplace::color::Rgba;
use audie_inplace::gnome::LayoutMode;
use audie_inplace::palette::Appearance;
use serde::Deserialize;
use zbus::blocking::Connection;
use zbus::zvariant::{OwnedValue, Type};

use super::bus::{Address, call, property};
use crate::monitors::{Described, Monitors};
use crate::panel::Theme;

const SHELL: Address<'static> = Address {
    name: "org.gnome.Shell",
    path: "/org/gnome/Shell",
};
const MUTTER: Address<'static> = Address {
    name: "org.gnome.Mutter.DisplayConfig",
    path: "/org/gnome/Mutter/DisplayConfig",
};
const PORTAL: Address<'static> = Address {
    name: "org.freedesktop.portal.Desktop",
    path: "/org/freedesktop/portal/desktop",
};
/// `color-scheme` when the user asked for dark apps.
const PREFER_DARK: u32 = 1;

type Properties = HashMap<String, OwnedValue>;
/// Connector, vendor, product and serial.
type MonitorId = (String, String, String, String);

#[derive(Deserialize, Type)]
struct Mode {
    _id: String,
    width: i32,
    height: i32,
    _refresh: f64,
    _preferred_scale: f64,
    _scales: Vec<f64>,
    properties: Properties,
}

#[derive(Deserialize, Type)]
struct Physical {
    id: MonitorId,
    modes: Vec<Mode>,
    _properties: Properties,
}

#[derive(Deserialize, Type)]
struct Logical {
    x: i32,
    y: i32,
    scale: f64,
    transform: u32,
    _primary: bool,
    monitors: Vec<MonitorId>,
    _properties: Properties,
}

/// The answer of `GetCurrentState`.
#[derive(Deserialize, Type)]
struct State {
    _serial: u32,
    monitors: Vec<Physical>,
    logical: Vec<Logical>,
    properties: Properties,
}

impl Physical {
    /// The size it is set to now.
    fn pixels(&self) -> Option<(i32, i32)> {
        let current = |mode: &&Mode| {
            let is_current = mode.properties.get("is-current");
            is_current.is_some_and(|v| bool::try_from(v).unwrap_or(false))
        };
        self.modes
            .iter()
            .find(current)
            .map(|mode| (mode.width, mode.height))
    }
}

pub(super) fn shell_version(session: &Connection) -> Option<u32> {
    let version: String = property(session, SHELL, "org.gnome.Shell", "ShellVersion").ok()?;
    version.split('.').next()?.parse().ok()
}

pub(super) fn monitors(session: &Connection) -> Option<Monitors> {
    let state: State = call(session, MUTTER, MUTTER.name, "GetCurrentState", &()).ok()?;
    let layout = match state.properties.get("layout-mode") {
        Some(value) => LayoutMode::from_dbus(u32::try_from(value).ok()?)?,
        None => LayoutMode::Logical,
    };
    let described: Vec<Described> = state
        .logical
        .iter()
        .filter_map(|logical| {
            let monitor = state
                .monitors
                .iter()
                .find(|m| logical.monitors.contains(&m.id))?;
            Some(Described {
                at: (logical.x, logical.y),
                pixels: monitor.pixels()?,
                scale: logical.scale,
                transform: logical.transform,
            })
        })
        .collect();
    Monitors::new(layout, &described)
}

pub(super) fn theme(session: &Connection) -> Theme {
    let default = Theme::default();
    let dark = setting(session, "color-scheme")
        .and_then(|v| u32::try_from(v).ok())
        .is_some_and(|scheme| scheme == PREFER_DARK);
    Theme {
        appearance: if dark {
            Appearance::Dark
        } else {
            default.appearance
        },
        selection: setting(session, "accent-color")
            .and_then(|v| <(f64, f64, f64)>::try_from(v).ok())
            .map(|(r, g, b)| Rgba { r, g, b, a: 1.0 })
            // Out of range is how the portal says that there is none.
            .filter(|c| [c.r, c.g, c.b].iter().all(|v| (0.0..=1.0).contains(v)))
            .unwrap_or(default.selection),
    }
}

/// A setting of the desktop, through the portal, which works in a sandbox too.
fn setting(session: &Connection, name: &str) -> Option<OwnedValue> {
    let interface = "org.freedesktop.portal.Settings";
    let ask = ("org.freedesktop.appearance", name);
    call(session, PORTAL, interface, "ReadOne", &ask).ok()
}
