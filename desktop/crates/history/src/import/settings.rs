//! `settings_store.json` of the old app: its settings and its pronunciation dictionary.

use std::fs;
use std::io;
use std::time::Duration;

use audie_contract::{
    BarPlace, HighlightColor, HighlightStyle, Language, MAX_SPEED, MAX_WAIT, MIN_SPEED, MIN_WAIT,
    Settings,
};
use audie_text::language::Lang;
use audie_text::pronunciation::{PronunciationRule, rules_from_json};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use super::shortcut::translate;
use super::{ImportError, OldProfile};
use crate::Retention;

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// What the old app was set to, in the terms of the new one. Dictation did not exist there, so it
/// has the defaults of a new install, off.
#[derive(Debug, Clone, PartialEq)]
pub struct OldSettings {
    pub settings: Settings,
    pub rules: Vec<PronunciationRule>,
    /// How many readings the user chose to keep.
    pub retention: Retention,
    pub skipped: Vec<Skipped>,
}

/// Something the user had set, left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Skipped {
    /// Its name in the old file.
    pub field: &'static str,
    pub reason: SkippedReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkippedReason {
    /// The value is damaged, or was written by hand.
    Damaged,
    /// The new app has nothing that means the same.
    NoEquivalent,
}

impl OldProfile {
    /// The old settings. None when the old app saved none.
    pub fn settings(&self) -> Result<Option<OldSettings>, ImportError> {
        let bytes = match fs::read(self.settings_file()) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        // The parser's own error is dropped: it can quote the file.
        let Ok(Value::Object(mut file)) = serde_json::from_slice(&bytes) else {
            return Err(ImportError::Damaged);
        };
        let mut old = Reader::new(file.remove("settings"));
        let settings = settings(&mut old);
        let retention = retention(&mut old);
        report_what_has_no_place(&mut old);
        let rules = old.rules(file.remove("pronunciation_rules"));
        Ok(Some(OldSettings {
            settings,
            rules,
            retention,
            skipped: old.skipped,
        }))
    }
}

fn settings(old: &mut Reader) -> Settings {
    let mut new = Settings::default();
    if let Some(tag) = old.take::<String>("app_language") {
        new.language = match Lang::from_tag(&tag) {
            Some(Lang::PtBr) => Language::Portuguese,
            Some(Lang::EnUs | Lang::EnGb) => Language::English,
            _ => {
                old.skip("app_language", SkippedReason::NoEquivalent);
                Language::System
            }
        };
    }
    if let Some(launch) = old.take("autostart_enabled") {
        new.launch_at_login = launch;
    }
    if let Some(check) = old.take("update_checks_enabled") {
        new.check_for_updates = check;
    }
    if let Some(place) = old.take::<String>("overlay_position") {
        new.bar = match place.as_str() {
            "none" => BarPlace::Nowhere,
            "top" => BarPlace::Top,
            _ => BarPlace::Bottom,
        };
    }
    if let Some(factor) = old.take::<f64>("tts_speed") {
        let percent = (factor * 100.0).round();
        // In range, so the cast is exact.
        new.reading.speed = percent.clamp(f64::from(MIN_SPEED), f64::from(MAX_SPEED)) as u16;
    }
    if let Some(enabled) = old.take("word_highlight") {
        new.reading.highlight.enabled = enabled;
    }
    if let Some(color) = old.take::<String>("word_highlight_color") {
        match serde_json::from_value::<HighlightColor>(color.into()) {
            Ok(color) => new.reading.highlight.color = color,
            Err(_) => old.skip("word_highlight_color", SkippedReason::NoEquivalent),
        }
    }
    if let Some(style) = old.take::<String>("word_highlight_style") {
        match serde_json::from_value::<HighlightStyle>(style.into()) {
            Ok(style) => new.reading.highlight.style = style,
            Err(_) => old.skip("word_highlight_style", SkippedReason::NoEquivalent),
        }
    }
    if let Some(spells) = old.take("text_normalizer_enabled") {
        new.reading.spell_out = spells;
    }
    rewriting(old, &mut new);
    voices(old, &mut new);
    shortcuts(old, &mut new);
    new
}

/// The language model that went over the texts. Its key is in the keychain, where the new app looks
/// for it under the same name.
fn rewriting(old: &mut Reader, new: &mut Settings) {
    /// What nobody chose. The new app waits longer.
    const OLD_WAIT: u64 = 8000;
    let Some(model) = old.take::<Map<String, Value>>("llm_preprocess") else {
        return;
    };
    let text = |field: &str| {
        let text = model.get(field)?.as_str()?.trim();
        (!text.is_empty()).then(|| text.to_owned())
    };
    new.reading.rewrite.enabled = model.get("enabled") == Some(&json!(true));
    new.reading.rewrite.instructions = text("system_prompt");
    new.assistant.address = text("base_url").unwrap_or_default();
    new.assistant.model = text("model").unwrap_or_default();
    let wait = model.get("timeout_ms").and_then(Value::as_u64);
    if let Some(wait) = wait.filter(|wait| *wait != OLD_WAIT) {
        let seconds = u16::try_from(wait.div_ceil(1000)).unwrap_or(MAX_WAIT);
        new.assistant.wait = seconds.clamp(MIN_WAIT, MAX_WAIT);
    }
    if text("extra_params").is_some() {
        old.skip("llm_preprocess.extra_params", SkippedReason::NoEquivalent);
    }
}

/// The voices the user chose. A version before 0.3 had one voice for everything, which counts for
/// the language it speaks.
fn voices(old: &mut Reader, new: &mut Settings) {
    let voices = &mut new.reading.voices;
    // The main language last, so it wins when both are the same.
    for (language, voice) in [
        ("secondary_language", "secondary_voice"),
        ("primary_language", "primary_voice"),
    ] {
        let language = old.take::<Lang>(language);
        if let (Some(language), Some(voice)) = (language, old.take::<String>(voice)) {
            voices.insert(language.tag().to_owned(), voice);
        }
    }
    let single = old.take::<String>("selected_kokoro_voice");
    if voices.is_empty()
        && let Some(voice) = single
        && let Some(language) = Lang::of_kokoro_voice(&voice)
    {
        voices.insert(language.tag().to_owned(), voice);
    }
}

fn shortcuts(old: &mut Reader, new: &mut Settings) {
    let mut bindings = old
        .take::<Map<String, Value>>("bindings")
        .unwrap_or_default();
    let mut binding = |ids: &[&str]| {
        ids.iter()
            .find_map(|id| bindings.remove(*id))
            .and_then(|binding| Some(binding.get("current_binding")?.as_str()?.to_owned()))
    };
    // "transcribe" is the name the reading shortcut had at first.
    if let Some(keys) = binding(&["speak", "transcribe"]) {
        match translate(&keys) {
            Some(keys) => new.reading.shortcut = keys,
            None => old.skip("bindings.speak", SkippedReason::NoEquivalent),
        }
    }
    if let Some(keys) = binding(&["play_pause"]).filter(|keys| keys != "disabled") {
        new.reading.pause_shortcut = translate(&keys);
        if new.reading.pause_shortcut.is_none() {
            old.skip("bindings.play_pause", SkippedReason::NoEquivalent);
        }
    }
    // The old app read with the shortcut that dictates in the new one. The user knows it as the one
    // that reads, so dictation takes the one that got free.
    if new.dictation.shortcut == new.reading.shortcut {
        new.dictation.shortcut = Settings::default().reading.shortcut;
    }
}

fn retention(old: &mut Reader) -> Retention {
    const FIELD: &str = "history_retention_period";
    let limit = old.take("history_limit").unwrap_or(3);
    let period = old
        .take::<String>(FIELD)
        .or_else(|| old.take("recording_retention_period"));
    match period.as_deref() {
        None | Some("preserve_limit") => Retention::Newest(limit),
        Some("never") => Retention::Everything,
        Some("days3") => Retention::For(3 * DAY),
        Some("weeks2") => Retention::For(14 * DAY),
        Some("months3") => Retention::For(90 * DAY),
        Some(_) => {
            // Keeping too much can be undone, and deleting cannot.
            old.skip(FIELD, SkippedReason::Damaged);
            Retention::Everything
        }
    }
}

/// Reports the settings the user had changed from the old default and the new app does not have.
/// What only changed how the old app worked inside is not reported.
fn report_what_has_no_place(old: &mut Reader) {
    for (field, default) in [
        ("selected_output_device", Value::Null),
        ("audio_feedback", json!(false)),
        ("start_hidden", json!(false)),
        ("show_tray_icon", json!(true)),
        ("update_checks_enabled", json!(true)),
        ("tts_continue_with_selection", json!(true)),
        ("in_place_highlight", json!(true)),
        ("model_unload_timeout", json!("never")),
    ] {
        if old.take::<Value>(field).is_some_and(|set| set != default) {
            old.skip(field, SkippedReason::NoEquivalent);
        }
    }
}

/// Takes the old fields one by one, so a damaged one costs only itself.
struct Reader {
    fields: Map<String, Value>,
    skipped: Vec<Skipped>,
}

impl Reader {
    fn new(settings: Option<Value>) -> Self {
        let mut reader = Self {
            fields: Map::new(),
            skipped: Vec::new(),
        };
        match settings {
            Some(Value::Object(fields)) => reader.fields = fields,
            Some(_) => reader.skip("settings", SkippedReason::Damaged),
            None => {}
        }
        reader
    }

    fn take<T: DeserializeOwned>(&mut self, field: &'static str) -> Option<T> {
        let value = self.fields.remove(field).filter(|value| !value.is_null())?;
        let read = serde_json::from_value(value).ok();
        if read.is_none() {
            self.skip(field, SkippedReason::Damaged);
        }
        read
    }

    fn skip(&mut self, field: &'static str, reason: SkippedReason) {
        self.skipped.push(Skipped { field, reason });
    }

    fn rules(&mut self, saved: Option<Value>) -> Vec<PronunciationRule> {
        let Some(saved) = saved else {
            return Vec::new();
        };
        let count = saved.as_array().map(Vec::len);
        let rules = rules_from_json(saved);
        if count != Some(rules.len()) {
            self.skip("pronunciation_rules", SkippedReason::Damaged);
        }
        rules
    }
}
