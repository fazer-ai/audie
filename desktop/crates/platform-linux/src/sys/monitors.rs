//! The main screen, from the X server and from GNOME.

use std::collections::HashMap;

use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _};
use zbus::Connection;
use zbus::wire::OwnedVariant;

use super::xserver::{Failure, Server};
use crate::bar::place::{Area, Screen};

pub(super) fn main_screen(server: &Server) -> Result<Screen, Failure> {
    let monitors = server
        .connection
        .randr_get_monitors(server.root, true)?
        .reply()?
        .monitors;
    let main = monitors
        .iter()
        .find(|monitor| monitor.primary)
        .or(monitors.first())
        .ok_or("no monitor")?;
    let area = Area {
        x: main.x.into(),
        y: main.y.into(),
        width: main.width.into(),
        height: main.height.into(),
    };
    let points = match zbus::block_on(width_in_points()) {
        Ok(points) => points,
        Err(error) => {
            tracing::debug!(%error, "GNOME did not say the scale");
            None
        }
    };
    Ok(Screen::new(area, &usable(server)?, points))
}

/// What GNOME leaves for windows in the first workspace, which is the same in all of them. X11 has
/// no such list of its own: `_NET_WORKAREA` is one area for all the monitors.
fn usable(server: &Server) -> Result<Vec<Area>, Failure> {
    let property = server.atom("_GTK_WORKAREAS_D0")?;
    let reply = server
        .connection
        .get_property(false, server.root, property, AtomEnum::CARDINAL, 0, 256)?
        .reply()?;
    let numbers: Vec<i32> = reply
        .value32()
        .map(|numbers| {
            numbers
                .filter_map(|number| number.try_into().ok())
                .collect()
        })
        .unwrap_or_default();
    let (areas, _) = numbers.as_chunks::<4>();
    Ok(areas
        .iter()
        .map(|&[x, y, width, height]| Area {
            x,
            y,
            width,
            height,
        })
        .collect())
}

type Properties = HashMap<String, OwnedVariant>;
/// Connector, maker, model and serial number.
type Name = (String, String, String, String);
/// Id, width, height, rate, best scale, scales.
type Mode = (String, i32, i32, f64, f64, Vec<f64>, Properties);
type Monitor = (Name, Vec<Mode>, Properties);
/// X, y, scale, rotation, whether it is the main one, the monitors that show it.
type Logical = (i32, i32, f64, u32, bool, Vec<Name>, Properties);
type State = (u32, Vec<Monitor>, Vec<Logical>, Properties);

async fn width_in_points() -> zbus::Result<Option<f64>> {
    let answer = Connection::session()
        .await?
        .call_method(
            Some("org.gnome.Mutter.DisplayConfig"),
            "/org/gnome/Mutter/DisplayConfig",
            Some("org.gnome.Mutter.DisplayConfig"),
            "GetCurrentState",
            &(),
        )
        .await?;
    let (_, monitors, screens, _): State = answer.body().deserialize()?;
    Ok(main_width(&monitors, &screens))
}

fn main_width(monitors: &[Monitor], screens: &[Logical]) -> Option<f64> {
    let (_, _, scale, rotation, _, shown_by, _) = screens.iter().find(|screen| screen.4)?;
    let name = shown_by.first()?;
    let (_, modes, _) = monitors.iter().find(|monitor| monitor.0 == *name)?;
    let (_, width, height, ..) = modes.iter().find(|mode| {
        mode.6
            .get("is-current")
            .is_some_and(|value| value.downcast_ref::<bool>().unwrap_or(false))
    })?;
    // Odd ones are on their side.
    let across = if rotation % 2 == 0 { width } else { height };
    Some(f64::from(*across) / scale)
}
