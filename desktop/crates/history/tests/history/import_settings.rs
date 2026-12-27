use std::fs;
use std::time::Duration;

use audie_contract::{
    DictationSettings, HighlightColor, HighlightStyle, Language, ReadingSettings, Settings,
};
use audie_history::Retention;
use audie_history::import::{ImportError, OldProfile, OldSettings, Skipped, SkippedReason};
use serde_json::{Value, json};
use tempfile::TempDir;

fn profile(file: &[u8]) -> (TempDir, OldProfile) {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("settings_store.json"), file).unwrap();
    let profile = OldProfile::find(folder.path()).unwrap();
    (folder, profile)
}

fn import(file: &Value) -> OldSettings {
    let (_folder, profile) = profile(file.to_string().as_bytes());
    profile.settings().unwrap().unwrap()
}

fn binding(id: &str, keys: &str) -> Value {
    json!({
        "id": id,
        "name": "Shortcut",
        "description": "A shortcut.",
        "default_binding": "option+space",
        "current_binding": keys,
    })
}

/// The file 0.4.1 writes for someone who changed nothing.
fn untouched() -> Value {
    json!({
        "settings": {
            "bindings": {
                "speak": binding("speak", "ctrl+space"),
                "play_pause": binding("play_pause", "disabled"),
            },
            "audio_feedback": false,
            "audio_feedback_volume": 1.0,
            "sound_theme": "marimba",
            "start_hidden": false,
            "autostart_enabled": false,
            "update_checks_enabled": true,
            "selected_model": "canora-portuguese",
            "selected_output_device": null,
            "selected_kokoro_voice": null,
            "selected_language": null,
            "primary_language": "pt-BR",
            "primary_voice": null,
            "secondary_language": "en-US",
            "secondary_voice": null,
            "show_close_button": true,
            "overlay_position": "bottom",
            "debug_mode": false,
            "log_level": "debug",
            "model_unload_timeout": "never",
            "history_limit": 3,
            "history_retention_period": "preserve_limit",
            "app_language": "pt-BR",
            "keyboard_implementation": "handy_keys",
            "show_tray_icon": true,
            "tts_speed": 1.0,
            "tts_shorten_first_chunk": true,
            "tts_continue_with_selection": true,
            "text_normalizer_enabled": true,
            "llm_preprocess": {
                "enabled": false,
                "base_url": "",
                "model": "",
                "system_prompt": null,
                "timeout_ms": 8000,
                "extra_params": ""
            },
            "preprocess_cache_enabled": true,
            "word_highlight": true,
            "word_highlight_style": "marker",
            "word_highlight_color": "yellow",
            "in_place_highlight": true
        }
    })
}

fn with(changes: Value) -> Value {
    let mut file = untouched();
    let settings = file["settings"].as_object_mut().unwrap();
    settings.extend(changes.as_object().unwrap().clone());
    file
}

#[test]
fn an_untouched_install_only_brings_its_shortcut_and_language() {
    let defaults = Settings::default();
    // On macOS the default dictation shortcut is another one, so there is no clash to solve.
    let dictation = if defaults.dictation.shortcut == "ctrl+space" {
        defaults.reading.shortcut.clone()
    } else {
        defaults.dictation.shortcut.clone()
    };
    assert_eq!(
        import(&untouched()),
        OldSettings {
            settings: Settings {
                language: Language::Portuguese,
                reading: ReadingSettings {
                    shortcut: "ctrl+space".into(),
                    ..defaults.reading
                },
                dictation: DictationSettings {
                    shortcut: dictation,
                    ..defaults.dictation
                },
                ..defaults
            },
            rules: Vec::new(),
            retention: Retention::Newest(3),
            skipped: Vec::new(),
        }
    );
}

#[test]
fn what_the_user_chose_comes_along() {
    let mut file = with(json!({
        "bindings": {
            "speak": binding("speak", "ctrl+shift+k"),
            "play_pause": binding("play_pause", "ctrl+shift+page up"),
        },
        "autostart_enabled": true,
        "app_language": "en-US",
        "primary_voice": "pf_beatriz",
        "secondary_voice": "am_michael",
        "tts_speed": 1.35,
        "word_highlight": false,
        "word_highlight_color": "green",
        "history_retention_period": "weeks2",
    }));
    file["pronunciation_rules"] = json!([
        {"id": "1", "term": "fazer.ai", "replacement": "fazer ponto a i", "case_sensitive": true, "enabled": false},
        {"id": "2", "term": "SQL", "replacement": "ésse quê éle"},
    ]);
    let imported = import(&file);

    let settings = &imported.settings;
    assert!(settings.launch_at_login);
    assert_eq!(settings.language, Language::English);
    let reading = &settings.reading;
    assert_eq!(reading.shortcut, "ctrl+shift+k");
    assert_eq!(reading.pause_shortcut.as_deref(), Some("ctrl+shift+pageup"));
    assert_eq!(reading.speed, 135);
    assert!(!reading.highlight.enabled);
    assert_eq!(reading.highlight.color, HighlightColor::Green);
    assert_eq!(
        json!(reading.voices),
        json!({"pt-BR": "pf_beatriz", "en-US": "am_michael"})
    );
    assert_eq!(
        imported.retention,
        Retention::For(Duration::from_secs(14 * 24 * 60 * 60))
    );
    let rules: Vec<_> = imported
        .rules
        .iter()
        .map(|rule| (rule.term.as_str(), rule.case_sensitive, rule.enabled))
        .collect();
    assert_eq!(rules, [("fazer.ai", true, false), ("SQL", false, true)]);
    assert_eq!(imported.skipped, []);
}

#[test]
fn dictation_gives_way_to_the_shortcut_of_the_reading() {
    let default = Settings::default();
    let imported = import(&with(json!({
        "bindings": {"speak": binding("speak", &default.dictation.shortcut)},
    })));
    let settings = imported.settings;
    assert_eq!(settings.reading.shortcut, default.dictation.shortcut);
    assert_eq!(settings.dictation.shortcut, default.reading.shortcut);
}

#[test]
fn a_file_from_the_first_versions_is_understood() {
    let imported = import(&json!({
        "settings": {
            "bindings": {"transcribe": binding("transcribe", "ctrl+f9")},
            "audio_feedback": false,
            "selected_kokoro_voice": "bf_emma",
            "recording_retention_period": "months3",
        }
    }));
    let reading = &imported.settings.reading;
    assert_eq!(reading.shortcut, "ctrl+f9");
    assert_eq!(json!(reading.voices), json!({"en-GB": "bf_emma"}));
    assert_eq!(
        imported.retention,
        Retention::For(Duration::from_secs(90 * 24 * 60 * 60))
    );
    assert_eq!(imported.skipped, []);
}

#[test]
fn a_damaged_field_costs_only_itself() {
    let mut file = with(json!({
        "tts_speed": "fast",
        "primary_voice": 7,
        "secondary_voice": "am_michael",
        "history_retention_period": "days9",
        "bindings": {"speak": {"current_binding": "fn+space"}},
    }));
    file["pronunciation_rules"] = json!([
        {"id": "1", "term": "SQL", "replacement": "esse"},
        {"term": "no id"},
    ]);
    let imported = import(&file);

    let reading = &imported.settings.reading;
    assert_eq!(reading.speed, 100);
    assert_eq!(reading.shortcut, Settings::default().reading.shortcut);
    assert_eq!(json!(reading.voices), json!({"en-US": "am_michael"}));
    // Deleting by a guess is worse than keeping too much.
    assert_eq!(imported.retention, Retention::Everything);
    assert_eq!(imported.rules.len(), 1);
    assert_eq!(
        imported.skipped,
        [
            ("tts_speed", SkippedReason::Damaged),
            ("primary_voice", SkippedReason::Damaged),
            ("bindings.speak", SkippedReason::NoEquivalent),
            ("history_retention_period", SkippedReason::Damaged),
            ("pronunciation_rules", SkippedReason::Damaged),
        ]
        .map(|(field, reason)| Skipped { field, reason })
    );
}

#[test]
fn a_choice_the_new_app_does_not_have_is_reported() {
    let imported = import(&with(json!({
        "app_language": "fr",
        "word_highlight_color": "purple",
        "word_highlight_style": "underline",
        "selected_output_device": "Headphones",
        "llm_preprocess": {"extra_params": "{\"top_p\": 1}"},
    })));
    assert_eq!(imported.settings.language, Language::System);
    let highlight = &imported.settings.reading.highlight;
    assert_eq!(highlight.color, HighlightColor::Purple);
    assert_eq!(highlight.style, HighlightStyle::Underline);
    let fields: Vec<_> = imported.skipped.iter().map(|skip| skip.field).collect();
    assert_eq!(
        fields,
        [
            "app_language",
            "llm_preprocess.extra_params",
            "selected_output_device",
        ]
    );
}

#[test]
fn a_speed_out_of_range_is_brought_into_it() {
    for (old, new) in [(0.1, 50), (99.0, 450), (0.55, 55)] {
        let imported = import(&with(json!({"tts_speed": old})));
        assert_eq!(imported.settings.reading.speed, new);
    }
}

#[test]
fn a_damaged_file_is_an_error_that_does_not_quote_it() {
    for file in [
        r#"{"settings": {"tts_speed": 1.0, "secret"#,
        r#"["secret"]"#,
        "",
    ] {
        let (_folder, profile) = profile(file.as_bytes());
        let error = profile.settings().unwrap_err();
        assert!(matches!(error, ImportError::Damaged));
        assert!(!format!("{error:?}").contains("secret"));
    }
}

#[test]
fn a_folder_without_the_old_app_is_no_profile() {
    let folder = tempfile::tempdir().unwrap();
    assert!(OldProfile::find(folder.path()).is_none());
    assert!(OldProfile::find(&folder.path().join("missing")).is_none());
}

#[test]
fn a_profile_without_settings_has_none() {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("history.db"), b"").unwrap();
    let profile = OldProfile::find(folder.path()).unwrap();
    assert_eq!(profile.settings().unwrap(), None);
}

#[test]
fn the_model_that_rewrote_the_texts_goes_on_doing_it() {
    let imported = import(&with(json!({
        "text_normalizer_enabled": false,
        "llm_preprocess": {
            "enabled": true,
            "base_url": "https://api.example.com/v1",
            "model": "small",
            "system_prompt": "Leia como um locutor.",
            "timeout_ms": 20_500,
            "extra_params": "",
        },
    })));
    let Settings {
        reading, assistant, ..
    } = imported.settings;
    assert!(!reading.spell_out && reading.rewrite.enabled);
    let instructions = reading.rewrite.instructions.as_deref();
    assert_eq!(instructions, Some("Leia como um locutor."));
    assert_eq!(assistant.address, "https://api.example.com/v1");
    assert_eq!((assistant.model.as_str(), assistant.wait), ("small", 21));
    assert_eq!(imported.skipped, []);
}
