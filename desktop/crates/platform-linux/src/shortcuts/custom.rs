//! Custom shortcuts of GNOME, the ones the person sees in Settings under Keyboard.
//!
//! GNOME keeps the ones of all apps and of the person in one list. This writes only the entries of
//! this app, whose path has the app's id, and leaves the list alone when it cannot read it whole.

use super::accelerator::Accelerator;
use super::{Action, Shortcut, ShortcutError};

const LIST: (&str, &str) = (
    "org.gnome.settings-daemon.plugins.media-keys",
    "custom-keybindings",
);
const ENTRY: &str = "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding";
const FOLDER: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/";

/// Where GNOME has the keys it uses itself.
const TAKEN_BY_GNOME: [&str; 5] = [
    "org.gnome.settings-daemon.plugins.media-keys",
    "org.gnome.desktop.wm.keybindings",
    "org.gnome.shell.keybindings",
    "org.gnome.mutter.keybindings",
    "org.gnome.mutter.wayland.keybindings",
];

/// The settings of GNOME, as text in the format of GVariant.
pub(crate) trait Settings {
    /// `schema` can have a path after a colon.
    fn get(&self, schema: &str, key: &str) -> Result<String, String>;
    fn set(&self, schema: &str, key: &str, value: &str) -> Result<(), String>;
    /// Every key of a schema, as lines of `schema key value`. Empty for one that is not installed.
    fn all_of(&self, schema: &str) -> String;
    /// Takes away everything under a schema with a path.
    fn reset(&self, schema: &str) -> Result<(), String>;
}

pub(crate) struct Ours<'a> {
    pub(crate) app_id: &'a str,
    pub(crate) program: &'a str,
}

impl Ours<'_> {
    pub(crate) fn set(
        &self,
        settings: &impl Settings,
        shortcut: &Shortcut,
    ) -> Result<(), ShortcutError> {
        let mut list = list(settings)?;
        let path = self.path(shortcut.action);
        if is_taken(settings, &list, &path, &shortcut.keys) {
            return Err(ShortcutError::Taken);
        }
        let entry = format!("{ENTRY}:{path}");
        let command = format!("{} {}", shell(self.program), shortcut.action.argument());
        for (key, value) in [
            ("name", shortcut.label.as_str()),
            ("command", &command),
            ("binding", &shortcut.keys.to_gnome()),
        ] {
            settings.set(&entry, key, &quote(value)).map_err(failed)?;
        }
        if !list.contains(&path) {
            list.push(path);
            write_list(settings, &list)?;
        }
        Ok(())
    }

    /// Does nothing when the shortcut is not there.
    pub(crate) fn remove(
        &self,
        settings: &impl Settings,
        action: Action,
    ) -> Result<(), ShortcutError> {
        let mut list = list(settings)?;
        let path = self.path(action);
        let before = list.len();
        list.retain(|other| *other != path);
        if list.len() != before {
            write_list(settings, &list)?;
            settings.reset(&format!("{ENTRY}:{path}")).map_err(failed)?;
        }
        Ok(())
    }

    /// The keys the shortcut has now, which the person can change in Settings.
    pub(crate) fn keys(
        &self,
        settings: &impl Settings,
        action: Action,
    ) -> Result<Option<Accelerator>, ShortcutError> {
        let path = self.path(action);
        if !list(settings)?.contains(&path) {
            return Ok(None);
        }
        Ok(binding(settings, &path))
    }

    fn path(&self, action: Action) -> String {
        format!("{FOLDER}{}.{}/", self.app_id, action.id())
    }
}

fn is_taken(settings: &impl Settings, list: &[String], ours: &str, keys: &Accelerator) -> bool {
    let is_same = |text: &String| Accelerator::from_gnome(text).as_ref() == Ok(keys);
    list.iter()
        .filter(|path| *path != ours)
        .any(|path| binding(settings, path).as_ref() == Some(keys))
        || TAKEN_BY_GNOME.iter().any(|schema| {
            settings.all_of(schema).lines().any(|line| {
                let value = line.splitn(3, ' ').nth(2).unwrap_or_default();
                strings(value).is_some_and(|values| values.iter().any(is_same))
            })
        })
}

fn binding(settings: &impl Settings, path: &str) -> Option<Accelerator> {
    let text = settings.get(&format!("{ENTRY}:{path}"), "binding").ok()?;
    Accelerator::from_gnome(strings(&text)?.first()?).ok()
}

fn list(settings: &impl Settings) -> Result<Vec<String>, ShortcutError> {
    let text = settings.get(LIST.0, LIST.1).map_err(failed)?;
    strings(&text).ok_or_else(|| failed("the list of shortcuts is not one".to_owned()))
}

fn write_list(settings: &impl Settings, list: &[String]) -> Result<(), ShortcutError> {
    let items: Vec<String> = list.iter().map(|path| quote(path)).collect();
    settings
        .set(LIST.0, LIST.1, &format!("[{}]", items.join(", ")))
        .map_err(failed)
}

fn failed(detail: String) -> ShortcutError {
    ShortcutError::Failed { detail }
}

/// One word for the shell, whatever is in it.
fn shell(word: &str) -> String {
    format!("'{}'", word.replace('\'', r"'\''"))
}

fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\\', r"\\").replace('\'', r"\'"))
}

/// The strings of a GVariant that is one string or a list of them, and `None` for anything else.
fn strings(text: &str) -> Option<Vec<String>> {
    let text = text.trim();
    let text = text.strip_prefix("@as").unwrap_or(text).trim();
    let mut rest = match text.strip_prefix('[') {
        Some(inside) => inside.strip_suffix(']')?.trim(),
        None if text.is_empty() => return None,
        None => text,
    };
    let mut found = Vec::new();
    while !rest.is_empty() {
        let (string, after) = string(rest)?;
        found.push(string);
        rest = after.trim_start();
        if !rest.is_empty() {
            rest = rest.strip_prefix(',')?.trim_start();
        }
    }
    Some(found)
}

/// A string between quotes, single or double, and what comes after it.
fn string(text: &str) -> Option<(String, &str)> {
    let mut chars = text.char_indices();
    let (_, mark) = chars.next().filter(|(_, c)| matches!(c, '\'' | '"'))?;
    let mut read = String::new();
    while let Some((at, c)) = chars.next() {
        match c {
            _ if c == mark => return Some((read, text.get(at + 1..)?)),
            '\\' => match chars.next()?.1 {
                same @ ('\\' | '\'' | '"') => read.push(same),
                // The other escapes are for control characters, which none of these have.
                _ => return None,
            },
            _ => read.push(c),
        }
    }
    None
}
