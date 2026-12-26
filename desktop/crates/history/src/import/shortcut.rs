//! Shortcuts in the spelling of the old app, turned into the one of the new.

const OPTION: &str = if cfg!(target_os = "macos") {
    "option"
} else {
    "alt"
};
const COMMAND: &str = if cfg!(target_os = "macos") {
    "command"
} else {
    "super"
};

/// The order the modifiers are written in, so equal shortcuts are equal text.
const MODIFIERS: [&str; 4] = ["ctrl", OPTION, "shift", COMMAND];

/// None for what the new app cannot register: `fn`, a mouse button, modifiers alone, and a key whose
/// name meant two keys. A modifier of one side becomes the modifier of both.
pub(super) fn translate(old: &str) -> Option<String> {
    let mut modifiers = [false; MODIFIERS.len()];
    let mut key = None;
    for part in old.split('+') {
        let part = part.trim().to_lowercase();
        match modifier(&part) {
            Some(found) => modifiers[found] = true,
            None if key.is_none() => key = Some(key_name(&part)?),
            None => return None,
        }
    }
    let key = key?;
    let mut parts: Vec<&str> = MODIFIERS
        .into_iter()
        .zip(modifiers)
        .filter_map(|(name, held)| held.then_some(name))
        .collect();
    parts.push(&key);
    Some(parts.join("+"))
}

/// The position of a modifier in [`MODIFIERS`].
fn modifier(part: &str) -> Option<usize> {
    let part = part
        .strip_suffix("_left")
        .or_else(|| part.strip_suffix("_right"))
        .unwrap_or(part);
    match part {
        "ctrl" | "control" => Some(0),
        "option" | "opt" | "alt" => Some(1),
        "shift" => Some(2),
        "command" | "cmd" | "super" | "win" | "meta" => Some(3),
        _ => None,
    }
}

fn key_name(part: &str) -> Option<String> {
    let name = part.replace(' ', "").replace("keypad", "numpad");
    let known = match name.strip_prefix("numpad") {
        Some(digit) => is_digit(digit),
        None => {
            matches!(
                name.as_str(),
                "space"
                    | "tab"
                    | "enter"
                    | "esc"
                    | "escape"
                    | "backspace"
                    | "insert"
                    | "home"
                    | "end"
                    | "pageup"
                    | "pagedown"
                    | "up"
                    | "down"
                    | "left"
                    | "right"
                    | "capslock"
                    | "numlock"
                    | "scrolllock"
                    | "printscreen"
                    | "pause"
                    | "-"
                    | "="
                    | "["
                    | "]"
                    | "\\"
                    | ";"
                    | "'"
                    | ","
                    | "."
                    | "/"
                    | "`"
            ) || is_digit(&name)
                || (name.len() == 1 && name.as_bytes()[0].is_ascii_lowercase())
                || is_function_key(&name)
        }
    };
    known.then_some(name)
}

fn is_digit(name: &str) -> bool {
    name.len() == 1 && name.as_bytes()[0].is_ascii_digit()
}

fn is_function_key(name: &str) -> bool {
    name.strip_prefix('f')
        .and_then(|number| number.parse::<u8>().ok())
        .is_some_and(|number| (1..=24).contains(&number))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shortcut_keeps_its_keys() {
        for (old, new) in [
            ("alt+p", format!("{OPTION}+p")),
            ("Shift + Ctrl+K", "ctrl+shift+k".to_owned()),
            (
                "super+shift_right+page up",
                format!("shift+{COMMAND}+pageup"),
            ),
            ("option_left+space", format!("{OPTION}+space")),
            ("ctrl+numpad 7", "ctrl+numpad7".to_owned()),
            ("ctrl+keypad7", "ctrl+numpad7".to_owned()),
            ("f13", "f13".to_owned()),
            ("ctrl+`", "ctrl+`".to_owned()),
        ] {
            assert_eq!(translate(old), Some(new), "{old}");
        }
    }

    #[test]
    fn a_shortcut_the_new_app_cannot_register_is_none() {
        for old in [
            "disabled",
            "",
            "fn+space",
            "option_right",
            "ctrl+mousex1",
            "ctrl+delete",
            "ctrl+a+b",
            "ctrl+numpad +",
            "f25",
            "ctrl+é",
        ] {
            assert_eq!(translate(old), None, "{old}");
        }
    }
}
