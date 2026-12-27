use std::cell::RefCell;
use std::collections::BTreeMap;

use crate::shortcuts::custom::{Ours, Settings};
use crate::shortcuts::{Action, Shortcut, ShortcutError};

const MEDIA: &str = "org.gnome.settings-daemon.plugins.media-keys";
const FOLDER: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/";
const OURS: Ours<'static> = Ours {
    app_id: "ai.fazer.audie",
    program: "/opt/caixa d'água/audie",
};

/// Keys by schema and name, with the text `gsettings` would print.
struct FakeSettings(RefCell<BTreeMap<(String, String), String>>);

impl FakeSettings {
    fn with_list(list: &str) -> Self {
        let fake = Self(RefCell::default());
        fake.put(MEDIA, "custom-keybindings", list);
        fake
    }

    /// The person made one: Ctrl+Alt+T opens a terminal.
    fn with_one_of_the_person() -> Self {
        let path = format!("{FOLDER}custom0/");
        let fake = Self::with_list(&format!("['{path}']"));
        let entry = entry(&path);
        fake.put(&entry, "name", "'Terminal'");
        fake.put(&entry, "command", "'kgx'");
        fake.put(&entry, "binding", "'<Primary><Alt>t'");
        fake
    }

    fn put(&self, schema: &str, key: &str, value: &str) {
        let id = (schema.to_owned(), key.to_owned());
        self.0.borrow_mut().insert(id, value.to_owned());
    }

    fn list(&self) -> String {
        self.get(MEDIA, "custom-keybindings").unwrap()
    }

    fn all(&self) -> BTreeMap<(String, String), String> {
        self.0.borrow().clone()
    }
}

impl Settings for FakeSettings {
    fn get(&self, schema: &str, key: &str) -> Result<String, String> {
        let id = (schema.to_owned(), key.to_owned());
        self.0.borrow().get(&id).cloned().ok_or(format!("no {key}"))
    }

    fn set(&self, schema: &str, key: &str, value: &str) -> Result<(), String> {
        self.put(schema, key, value);
        Ok(())
    }

    fn all_of(&self, schema: &str) -> String {
        self.0
            .borrow()
            .iter()
            .filter(|((other, _), _)| other == schema)
            .map(|((schema, key), value)| format!("{schema} {key} {value}\n"))
            .collect()
    }

    fn reset(&self, schema: &str) -> Result<(), String> {
        self.0.borrow_mut().retain(|(other, _), _| other != schema);
        Ok(())
    }
}

fn entry(path: &str) -> String {
    format!("{MEDIA}.custom-keybinding:{path}")
}

fn read_with(keys: &str) -> Shortcut {
    Shortcut {
        action: Action::Read,
        label: "Ler a seleção".to_owned(),
        keys: keys.parse().unwrap(),
    }
}

#[test]
fn a_shortcut_goes_next_to_the_ones_of_the_person() {
    let settings = FakeSettings::with_one_of_the_person();
    OURS.set(&settings, &read_with("ctrl+shift+s")).unwrap();
    let path = format!("{FOLDER}ai.fazer.audie.read/");
    assert_eq!(settings.list(), format!("['{FOLDER}custom0/', '{path}']"));
    let entry = entry(&path);
    assert_eq!(settings.get(&entry, "name").unwrap(), "'Ler a seleção'");
    assert_eq!(
        settings.get(&entry, "command").unwrap(),
        r"'\'/opt/caixa d\'\\\'\'água/audie\' --read'"
    );
    assert_eq!(
        settings.get(&entry, "binding").unwrap(),
        "'<Control><Shift>s'"
    );
}

#[test]
fn removing_leaves_everything_as_it_was() {
    let settings = FakeSettings::with_one_of_the_person();
    let before = settings.all();
    OURS.set(&settings, &read_with("ctrl+shift+s")).unwrap();
    OURS.remove(&settings, Action::Read).unwrap();
    OURS.remove(&settings, Action::Dictate).unwrap();
    assert_eq!(settings.all(), before);
}

#[test]
fn setting_again_changes_the_keys_and_not_the_list() {
    let settings = FakeSettings::with_list("@as []");
    OURS.set(&settings, &read_with("ctrl+shift+s")).unwrap();
    let list = settings.list();
    // Its own keys are not somebody else's.
    OURS.set(&settings, &read_with("ctrl+shift+s")).unwrap();
    OURS.set(&settings, &read_with("super+r")).unwrap();
    assert_eq!(settings.list(), list);
    assert_eq!(
        OURS.keys(&settings, Action::Read),
        Ok(Some("super+r".parse().unwrap()))
    );
    assert_eq!(OURS.keys(&settings, Action::Pause), Ok(None));
}

#[test]
fn keys_of_the_person_or_of_gnome_are_not_taken_from_them() {
    let settings = FakeSettings::with_one_of_the_person();
    settings.put(
        "org.gnome.desktop.wm.keybindings",
        "switch-input-source",
        "['<Super>space', 'XF86Keyboard']",
    );
    settings.put("org.gnome.desktop.wm.keybindings", "delay", "uint32 5");
    settings.put(MEDIA, "screensaver", "'<Super>l'");
    let before = settings.all();
    for keys in ["ctrl+alt+t", "super+space", "super+l"] {
        let refused = OURS.set(&settings, &read_with(keys));
        assert_eq!(refused, Err(ShortcutError::Taken), "{keys}");
    }
    assert_eq!(settings.all(), before);
}

#[test]
fn a_list_that_makes_no_sense_is_not_written_over() {
    for list in ["", "nothing", "['a'", "['a' 'b']", r"['a\n']", "[1, 2]"] {
        let settings = FakeSettings::with_list(list);
        if list.is_empty() {
            settings.0.borrow_mut().clear();
        }
        let before = settings.all();
        for done in [
            OURS.set(&settings, &read_with("super+r")),
            OURS.remove(&settings, Action::Read),
        ] {
            assert!(matches!(done, Err(ShortcutError::Failed { .. })), "{list}");
        }
        assert_eq!(settings.all(), before);
    }
}
