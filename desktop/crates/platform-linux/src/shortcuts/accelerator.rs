//! A key combination, in the way the settings of the app write it and the ways GNOME does.

use std::fmt;
use std::str::FromStr;

/// `ctrl+shift+s`, `super+space`, `f9`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Accelerator {
    ctrl: bool,
    alt: bool,
    shift: bool,
    logo: bool,
    /// As X11 names it (a keysym).
    key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("not a key combination")]
pub struct BadAccelerator;

/// Keys by other names than the ones of X11.
const NAMES: &[(&str, &str)] = &[
    ("enter", "Return"),
    ("esc", "Escape"),
    ("del", "Delete"),
    ("ins", "Insert"),
    ("pageup", "Page_Up"),
    ("pagedown", "Page_Down"),
    (",", "comma"),
    (".", "period"),
    ("/", "slash"),
    ("\\", "backslash"),
    (";", "semicolon"),
    ("'", "apostrophe"),
    ("`", "grave"),
    ("-", "minus"),
    ("=", "equal"),
    ("[", "bracketleft"),
    ("]", "bracketright"),
];

/// Keys whose name of X11 is the usual one, but for the capitals.
const SAME_NAMES: &[&str] = &[
    "space",
    "Return",
    "Escape",
    "Tab",
    "BackSpace",
    "Delete",
    "Insert",
    "Home",
    "End",
    "Page_Up",
    "Page_Down",
    "Up",
    "Down",
    "Left",
    "Right",
    "Pause",
    "Print",
    "Menu",
    "comma",
    "period",
    "slash",
    "backslash",
    "semicolon",
    "apostrophe",
    "grave",
    "minus",
    "equal",
    "bracketleft",
    "bracketright",
];

impl Accelerator {
    fn from_parts<'a>(
        parts: impl Iterator<Item = &'a str>,
        key: &str,
    ) -> Result<Self, BadAccelerator> {
        let mut read = Self {
            ctrl: false,
            alt: false,
            shift: false,
            logo: false,
            key: keysym(key).ok_or(BadAccelerator)?,
        };
        for part in parts {
            let held = match part.trim().to_ascii_lowercase().as_str() {
                "ctrl" | "control" | "primary" => &mut read.ctrl,
                "alt" | "option" | "mod1" => &mut read.alt,
                "shift" => &mut read.shift,
                "super" | "meta" | "cmd" | "command" | "mod4" => &mut read.logo,
                _ => return Err(BadAccelerator),
            };
            *held = true;
        }
        Ok(read)
    }

    /// `<Control><Shift>s`, as the settings of GNOME have it.
    pub(crate) fn from_gnome(text: &str) -> Result<Self, BadAccelerator> {
        let (modifiers, key) = match text.rfind('>') {
            Some(end) => text.split_at(end + 1),
            None => ("", text),
        };
        let modifiers = modifiers.split(['<', '>']).filter(|part| !part.is_empty());
        Self::from_parts(modifiers, key)
    }

    pub(crate) fn to_gnome(&self) -> String {
        self.write(["<Control>", "<Alt>", "<Shift>", "<Super>"])
    }

    /// `CTRL+SHIFT+s`, as the portal wants it (the "shortcuts" specification of freedesktop.org).
    pub(crate) fn to_portal(&self) -> String {
        self.write(["CTRL+", "ALT+", "SHIFT+", "LOGO+"])
    }

    fn write(&self, names: [&str; 4]) -> String {
        [self.ctrl, self.alt, self.shift, self.logo]
            .into_iter()
            .zip(names)
            .filter_map(|(held, name)| held.then_some(name))
            .chain([self.key.as_str()])
            .collect()
    }
}

impl FromStr for Accelerator {
    type Err = BadAccelerator;

    fn from_str(text: &str) -> Result<Self, BadAccelerator> {
        let mut parts: Vec<&str> = text.split('+').collect();
        let key = parts.pop().ok_or(BadAccelerator)?;
        Self::from_parts(parts.into_iter(), key)
    }
}

impl fmt::Display for Accelerator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.write(["ctrl+", "alt+", "shift+", "super+"]))
    }
}

fn keysym(key: &str) -> Option<String> {
    let key = key.trim();
    let lower = key.to_ascii_lowercase();
    let is_one = |c: fn(&u8) -> bool| key.len() == 1 && key.as_bytes().iter().all(c);
    if is_one(u8::is_ascii_alphanumeric) {
        return Some(lower);
    }
    if let Some(number) = lower.strip_prefix('f')
        && number.parse::<u8>().is_ok_and(|n| (1..=35).contains(&n))
    {
        return Some(format!("F{number}"));
    }
    if let Some((_, name)) = NAMES.iter().find(|(other, _)| *other == lower) {
        return Some((*name).to_owned());
    }
    SAME_NAMES
        .iter()
        .find(|name| name.eq_ignore_ascii_case(key))
        .map(|name| (*name).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_combination_is_written_the_way_each_side_reads_it() {
        for (text, gnome, portal) in [
            ("ctrl+shift+s", "<Control><Shift>s", "CTRL+SHIFT+s"),
            ("Ctrl+Space", "<Control>space", "CTRL+space"),
            ("alt+super+F9", "<Alt><Super>F9", "ALT+LOGO+F9"),
            ("esc", "Escape", "Escape"),
            ("ctrl+,", "<Control>comma", "CTRL+comma"),
        ] {
            let read: Accelerator = text.parse().unwrap();
            assert_eq!(read.to_gnome(), gnome);
            assert_eq!(read.to_portal(), portal);
            assert_eq!(read.to_string().parse(), Ok(read.clone()), "{text}");
            assert_eq!(Accelerator::from_gnome(gnome), Ok(read), "{text}");
        }
    }

    #[test]
    fn the_same_keys_are_equal_however_they_were_written() {
        let ours: Accelerator = "shift+ctrl+S".parse().unwrap();
        for theirs in ["<Shift><Primary>s", "<Ctrl><Shift>S", "<shift><control>s"] {
            assert_eq!(
                Accelerator::from_gnome(theirs),
                Ok(ours.clone()),
                "{theirs}"
            );
        }
    }

    #[test]
    fn what_is_not_a_combination_is_refused() {
        for text in [
            "", "ctrl", "ctrl+", "fn+a", "ctrl+f99", "ctrl+foo", "a+b", "ctrl+é",
        ] {
            assert_eq!(text.parse::<Accelerator>(), Err(BadAccelerator), "{text}");
        }
    }
}
