#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "a test stops at the first surprise"
)]

use audie_contract::ProCard;

use super::*;

fn file() -> (tempfile::TempDir, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("config").join("settings.json");
    (folder, path)
}

fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn what_is_saved_is_there_after_a_restart() {
    let (_folder, path) = file();
    let store = SettingsStore::open(path.clone());
    assert_eq!(store.origin(), Origin::New);
    store.update(|s| s.reading.speed = 200).unwrap();
    store.update(|s| s.bar_text = true).unwrap();

    let again = SettingsStore::open(path);
    assert_eq!(again.origin(), Origin::File);
    assert_eq!(again.current().settings.reading.speed, 200);
    assert!(again.current().settings.bar_text);
}

#[test]
fn a_save_from_an_old_copy_is_refused_and_brings_the_current_one() {
    let (_folder, path) = file();
    let store = SettingsStore::open(path);
    let mut stale = store.current();
    store.update(|s| s.dictation.keep_history = false).unwrap();
    stale.settings.reading.speed = 300;

    let Err(SettingsError::Changed { current }) = store.save(stale) else {
        panic!("an old copy was accepted");
    };
    assert!(!current.settings.dictation.keep_history);
    assert_eq!(store.current().settings.reading.speed, 100);
}

#[test]
fn a_damaged_file_falls_back_to_the_previous_one_and_is_kept_aside() {
    let (_folder, path) = file();
    let store = SettingsStore::open(path.clone());
    store.update(|s| s.reading.speed = 200).unwrap();
    store.update(|s| s.reading.speed = 300).unwrap();
    put(&path, "{\"reading\": {\"speed\": 3");

    let again = SettingsStore::open(path.clone());
    assert_eq!(again.origin(), Origin::Backup);
    assert_eq!(again.current().settings.reading.speed, 200);
    assert!(with_suffix(&path, ".damaged").exists());
}

#[test]
fn the_first_save_already_has_a_copy() {
    let (_folder, path) = file();
    let store = SettingsStore::open(path.clone());
    store.update(|s| s.reading.speed = 200).unwrap();
    put(&path, "");

    let again = SettingsStore::open(path);
    assert_eq!(again.origin(), Origin::Backup);
    assert_eq!(again.current().settings.reading.speed, 200);
}

#[test]
fn one_field_of_the_wrong_type_does_not_reset_the_others_in_silence() {
    let (_folder, path) = file();
    put(
        &path,
        r#"{"theme": 7, "dictation": {"keepHistory": false}}"#,
    );
    assert_eq!(SettingsStore::open(path).origin(), Origin::Reset);
}

#[test]
fn fields_of_a_newer_version_survive_a_save() {
    let (_folder, path) = file();
    put(
        &path,
        r#"{"version": 9, "future": [1], "reading": {"later": true, "speed": 150}}"#,
    );
    SettingsStore::open(path.clone())
        .update(|s| s.launch_at_login = true)
        .unwrap();
    let saved: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(saved["version"], 9);
    assert_eq!(saved["future"][0], 1);
    assert_eq!(saved["reading"]["later"], true);
    assert_eq!(saved["launchAtLogin"], true);
}

#[test]
fn a_voice_that_is_removed_does_not_come_back() {
    let (_folder, path) = file();
    let store = SettingsStore::open(path.clone());
    store
        .update(|s| {
            s.reading.voices.insert("pt-BR".into(), "a".into());
            s.reading.voices.insert("en".into(), "b".into());
        })
        .unwrap();
    store
        .update(|s| {
            s.reading.voices.remove("en");
        })
        .unwrap();
    let voices = SettingsStore::open(path).current().settings.reading.voices;
    assert_eq!(voices.keys().collect::<Vec<_>>(), ["pt-BR"]);
}

#[test]
fn a_value_out_of_range_is_refused_on_save_and_brought_back_on_read() {
    let (_folder, path) = file();
    put(&path, r#"{"reading": {"speed": 4000}}"#);
    let store = SettingsStore::open(path);
    assert_eq!(store.current().settings.reading.speed, MAX_SPEED);
    assert!(matches!(
        store.update(|s| s.reading.speed = MIN_SPEED - 1),
        Err(SettingsError::Invalid {
            field: "reading.speed"
        })
    ));
}

#[test]
fn a_failed_write_changes_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let blocker = folder.path().join("config");
    fs::write(&blocker, "a file where the folder should be").unwrap();
    let store = SettingsStore::open(blocker.join("settings.json"));
    assert!(matches!(
        store.update(|s| s.launch_at_login = true),
        Err(SettingsError::Write(_))
    ));
    assert_eq!(
        store.current(),
        SettingsDocument {
            revision: 0,
            settings: Settings::default()
        }
    );
}

#[test]
fn a_closed_card_stays_closed_and_a_file_from_before_it_starts_new() {
    let (_folder, path) = file();
    put(&path, "{\"version\": 2, \"reading\": {\"speed\": 200}}");
    let store = SettingsStore::open(path.clone());
    assert_eq!(store.current().settings.pro_card, ProCard::New);
    store.update(|s| s.pro_card = ProCard::Closed).unwrap();

    let again = SettingsStore::open(path);
    assert_eq!(again.current().settings.pro_card, ProCard::Closed);
    assert_eq!(again.current().settings.reading.speed, 200);
}

#[test]
fn a_speed_chosen_before_1x_was_250_words_a_minute_sounds_the_same() {
    for (before, after) in [(100, 100), (125, 90), (200, 140), (450, MAX_SPEED)] {
        let (_folder, path) = file();
        put(
            &path,
            &format!(r#"{{"version": 1, "reading": {{"speed": {before}}}}}"#),
        );
        let store = SettingsStore::open(path.clone());
        assert_eq!(store.current().settings.reading.speed, after);
        // Once, and not again at each opening.
        store.update(|s| s.launch_at_login = true).unwrap();
        let again = SettingsStore::open(path);
        assert_eq!(again.current().settings.reading.speed, after);
    }
}
