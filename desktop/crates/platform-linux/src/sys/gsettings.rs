//! The settings of GNOME, through the program that comes with GLib. The library is LGPL and would
//! be linked in for this alone.

use std::process::{Command, Stdio};

use crate::shortcuts::custom::Settings;

pub(crate) struct Gsettings;

impl Settings for Gsettings {
    fn get(&self, schema: &str, key: &str) -> Result<String, String> {
        run(&["get", schema, key])
    }

    fn set(&self, schema: &str, key: &str, value: &str) -> Result<(), String> {
        run(&["set", schema, key, value]).map(drop)
    }

    fn all_of(&self, schema: &str) -> String {
        run(&["list-recursively", schema]).unwrap_or_default()
    }

    fn reset(&self, schema: &str) -> Result<(), String> {
        run(&["reset-recursively", schema]).map(drop)
    }
}

fn run(arguments: &[&str]) -> Result<String, String> {
    let done = Command::new("gsettings")
        .args(arguments)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("gsettings did not run: {error}"))?;
    if done.status.success() {
        Ok(String::from_utf8_lossy(&done.stdout).trim().to_owned())
    } else {
        let said = String::from_utf8_lossy(&done.stderr);
        Err(format!("gsettings: {}", said.trim()))
    }
}

const INTERFACE: &str = "org.gnome.desktop.interface";
/// The bus of accessibility follows this one, both ways, and it outlives the session.
const ACCESSIBILITY: &str = "toolkit-accessibility";

/// Whether the apps describe what is in them. Browsers and Qt wait for it.
pub(crate) fn apps_describe_themselves() -> bool {
    Gsettings.get(INTERFACE, ACCESSIBILITY).as_deref() == Ok("true")
}

pub(crate) fn let_apps_describe_themselves() -> Result<(), String> {
    Gsettings.set(INTERFACE, ACCESSIBILITY, "true")
}

/// The person asked the system for less movement. Unknown is no.
pub(crate) fn reduced_motion() -> bool {
    Gsettings.get(INTERFACE, "enable-animations").as_deref() == Ok("false")
}
