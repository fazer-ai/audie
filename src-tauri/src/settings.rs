use crate::language::{Lang, ReadLanguages};
use crate::pronunciation::PronunciationRule;
use log::{debug, info, warn};
use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
use specta::Type;
use std::collections::hash_map::Entry;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use tauri::AppHandle;
use tauri_plugin_store::StoreExt;

#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq, Type)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

// Custom deserializer to handle both old numeric format (1-5) and new string format ("trace", "debug", etc.)
impl<'de> Deserialize<'de> for LogLevel {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct LogLevelVisitor;

        impl<'de> Visitor<'de> for LogLevelVisitor {
            type Value = LogLevel;

            fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
                formatter.write_str("a string or integer representing log level")
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<LogLevel, E> {
                match value.to_lowercase().as_str() {
                    "trace" => Ok(LogLevel::Trace),
                    "debug" => Ok(LogLevel::Debug),
                    "info" => Ok(LogLevel::Info),
                    "warn" => Ok(LogLevel::Warn),
                    "error" => Ok(LogLevel::Error),
                    _ => Err(E::unknown_variant(
                        value,
                        &["trace", "debug", "info", "warn", "error"],
                    )),
                }
            }

            fn visit_u64<E: de::Error>(self, value: u64) -> Result<LogLevel, E> {
                match value {
                    1 => Ok(LogLevel::Trace),
                    2 => Ok(LogLevel::Debug),
                    3 => Ok(LogLevel::Info),
                    4 => Ok(LogLevel::Warn),
                    5 => Ok(LogLevel::Error),
                    _ => Err(E::invalid_value(de::Unexpected::Unsigned(value), &"1-5")),
                }
            }
        }

        deserializer.deserialize_any(LogLevelVisitor)
    }
}

impl From<LogLevel> for tauri_plugin_log::LogLevel {
    fn from(level: LogLevel) -> Self {
        match level {
            LogLevel::Trace => tauri_plugin_log::LogLevel::Trace,
            LogLevel::Debug => tauri_plugin_log::LogLevel::Debug,
            LogLevel::Info => tauri_plugin_log::LogLevel::Info,
            LogLevel::Warn => tauri_plugin_log::LogLevel::Warn,
            LogLevel::Error => tauri_plugin_log::LogLevel::Error,
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Type)]
pub struct ShortcutBinding {
    pub id: String,
    pub name: String,
    pub description: String,
    pub default_binding: String,
    pub current_binding: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Type)]
#[serde(rename_all = "lowercase")]
pub enum OverlayPosition {
    None,
    Top,
    Bottom,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, Default, PartialEq, Eq, Type)]
#[serde(rename_all = "snake_case")]
pub enum ModelUnloadTimeout {
    #[default]
    Never,
    Immediately,
    // serde's snake_case turns `Min2` into "min2" while specta exports "min_2",
    // so spell the wire names out to keep Rust and the TS bindings in agreement.
    #[serde(rename = "min_2", alias = "min2")]
    Min2,
    #[serde(rename = "min_5", alias = "min5")]
    Min5,
    #[serde(rename = "min_10", alias = "min10")]
    Min10,
    #[serde(rename = "min_15", alias = "min15")]
    Min15,
    #[serde(rename = "hour_1", alias = "hour1")]
    Hour1,
    #[serde(rename = "sec_5", alias = "sec5")]
    Sec5, // Debug mode only
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Type)]
#[serde(rename_all = "snake_case")]
pub enum HistoryRetentionPeriod {
    Never,
    PreserveLimit,
    Days3,
    Weeks2,
    Months3,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Type)]
#[serde(rename_all = "snake_case")]
pub enum KeyboardImplementation {
    Tauri,
    HandyKeys,
}

impl Default for KeyboardImplementation {
    fn default() -> Self {
        // Default to HandyKeys on macOS and Windows. Linux uses Tauri by default
        // (HandyKeys is disabled on Linux due to Wayland instability).
        #[cfg(target_os = "linux")]
        return KeyboardImplementation::Tauri;
        #[cfg(not(target_os = "linux"))]
        return KeyboardImplementation::HandyKeys;
    }
}

/// When the reading window opens: only when asked for, kept open between
/// reads once opened, or by itself for a long text. `AutoLong` is not
/// offered on Windows.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, Default, PartialEq, Eq, Type)]
#[serde(rename_all = "snake_case")]
pub enum ReadingWindowMode {
    #[default]
    Manual,
    KeepOpen,
    AutoLong,
}

impl ReadingWindowMode {
    /// Whether this platform offers `mode`. Windows has no clean selection
    /// read, so the window never opens by itself there.
    pub fn is_supported(self) -> bool {
        !(cfg!(target_os = "windows") && self == ReadingWindowMode::AutoLong)
    }

    /// Parse a UI value, refusing an unknown mode and one this platform
    /// does not offer.
    pub fn from_setting_value(value: &str) -> Result<Self, String> {
        let mode: Self = serde_json::from_value(Value::String(value.to_string()))
            .map_err(|_| format!("Invalid reading window mode: {value}"))?;
        if !mode.is_supported() {
            return Err(format!("Reading window mode {value} is not available here"));
        }
        Ok(mode)
    }
}

/// How the word being read is lit: underlined, or filled like a
/// highlighter pen.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, Default, PartialEq, Eq, Type)]
#[serde(rename_all = "snake_case")]
pub enum WordHighlightStyle {
    #[default]
    Underline,
    Marker,
}

/// The color of the word highlight, from a fixed palette. Each color has
/// its values per surface in `src/lib/reading/highlightStyle.ts`, chosen
/// so the text on a marker fill keeps 4.5:1. A free color could not
/// promise that. Yellow, the classic highlighter, is the default: the
/// text read in place stays selected, and the system selection is blue by
/// default, so a blue marker would vanish into it. A saved color stays.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, Default, PartialEq, Eq, Type)]
#[serde(rename_all = "snake_case")]
pub enum WordHighlightColor {
    Blue,
    #[default]
    Yellow,
    Green,
    Pink,
    Orange,
    Purple,
}

/// Parse a UI value of a snake_case settings enum, refusing an unknown one.
fn enum_from_setting_value<T: serde::de::DeserializeOwned>(
    value: &str,
    what: &str,
) -> Result<T, String> {
    serde_json::from_value(Value::String(value.to_string()))
        .map_err(|_| format!("Invalid {what}: {value}"))
}

impl WordHighlightStyle {
    pub fn from_setting_value(value: &str) -> Result<Self, String> {
        enum_from_setting_value(value, "word highlight style")
    }
}

impl WordHighlightColor {
    pub fn from_setting_value(value: &str) -> Result<Self, String> {
        enum_from_setting_value(value, "word highlight color")
    }
}

impl ModelUnloadTimeout {
    /// Parse a UI or stored timeout value.
    ///
    /// Accepts both serde snake_case (`min_5`) and the compact UI leftovers
    /// (`min5`) so a settings write round-trips after restart.
    pub fn from_setting_value(value: &str) -> Result<Self, String> {
        serde_json::from_value(serde_json::Value::String(value.to_string()))
            .map_err(|_| format!("Invalid model unload timeout: {value}"))
    }

    pub fn to_minutes(self) -> Option<u64> {
        match self {
            ModelUnloadTimeout::Never => None,
            ModelUnloadTimeout::Immediately => Some(0), // Special case for immediate unloading
            ModelUnloadTimeout::Min2 => Some(2),
            ModelUnloadTimeout::Min5 => Some(5),
            ModelUnloadTimeout::Min10 => Some(10),
            ModelUnloadTimeout::Min15 => Some(15),
            ModelUnloadTimeout::Hour1 => Some(60),
            ModelUnloadTimeout::Sec5 => Some(0), // Special case for debug - handled separately
        }
    }

    pub fn to_seconds(self) -> Option<u64> {
        match self {
            ModelUnloadTimeout::Never => None,
            ModelUnloadTimeout::Immediately => Some(0), // Special case for immediate unloading
            ModelUnloadTimeout::Sec5 => Some(5),
            _ => self.to_minutes().map(|m| m * 60),
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Type)]
#[serde(rename_all = "snake_case")]
pub enum SoundTheme {
    Marimba,
    Pop,
    Custom,
}

impl SoundTheme {
    fn as_str(&self) -> &'static str {
        match self {
            SoundTheme::Marimba => "marimba",
            SoundTheme::Pop => "pop",
            SoundTheme::Custom => "custom",
        }
    }

    pub fn start_path(self) -> String {
        format!("resources/{}_start.wav", self.as_str())
    }

    pub fn stop_path(self) -> String {
        format!("resources/{}_stop.wav", self.as_str())
    }
}

/// Optional LLM rewrite of each chunk before synthesis (numbers, currency,
/// dates, acronyms, URLs, markdown), through an OpenAI-compatible
/// `/v1/chat/completions` endpoint. Off by default.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Type)]
#[serde(default)]
pub struct LlmPreprocessSettings {
    pub enabled: bool,
    /// e.g. `http://127.0.0.1:11434/v1`; `/chat/completions` is appended.
    pub base_url: String,
    pub model: String,
    // The API key is not here: it lives in the system keychain (see
    // `secrets`, account `LLM_PREPROCESS_API_KEY_ACCOUNT`).
    /// `None` uses the built-in default prompt, so improvements to it reach
    /// users who never edited theirs.
    pub system_prompt: Option<String>,
    /// Per-chunk budget; past it the chunk is read from its original text.
    pub timeout_ms: u64,
    /// Extra request fields as a JSON object (e.g.
    /// `{"reasoning_effort": "none"}`), empty for none. Sampling options
    /// only (see `preprocess::llm::check_extra_param`).
    pub extra_params: String,
}

impl Default for LlmPreprocessSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            base_url: String::new(),
            model: String::new(),
            system_prompt: None,
            timeout_ms: 8000,
            extra_params: String::new(),
        }
    }
}

/// A URL reduced to `scheme://host[:port]` for logs: path, query and
/// userinfo may carry tokens or credentials.
pub fn redact_url(url: &str) -> String {
    if url.trim().is_empty() {
        return String::new();
    }
    match reqwest::Url::parse(url.trim()) {
        Ok(parsed) => parsed.origin().ascii_serialization(),
        Err(_) => "<invalid url>".to_string(),
    }
}

/// Settings are dumped at debug level (e.g. at startup): never with the
/// endpoint's path, query or userinfo.
impl std::fmt::Debug for LlmPreprocessSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LlmPreprocessSettings")
            .field("enabled", &self.enabled)
            .field("base_url", &redact_url(&self.base_url))
            .field("model", &self.model)
            .field(
                "system_prompt",
                &self
                    .system_prompt
                    .as_ref()
                    .map(|p| format!("<{} chars>", p.chars().count())),
            )
            .field("timeout_ms", &self.timeout_ms)
            .field(
                "extra_params",
                &format!("<{} chars>", self.extra_params.chars().count()),
            )
            .finish()
    }
}

/// Revision of the LLM preprocessing config (endpoint, model and the key
/// bound to its origin), checked without blocking: a read pairs the config
/// with a key fetched off the settings lock and uses it only if no write
/// started or finished in between. Bumped by the preprocessing setter
/// around its whole transaction (keychain change and settings save).
pub struct ConfigRevision {
    writers: AtomicU64,
    revision: AtomicU64,
}

pub struct RevisionWrite<'a> {
    revision: &'a ConfigRevision,
}

impl ConfigRevision {
    pub const fn new() -> Self {
        Self {
            writers: AtomicU64::new(0),
            revision: AtomicU64::new(0),
        }
    }

    /// Marks a write in progress until the guard drops, which then
    /// publishes a new revision.
    pub fn begin_write(&self) -> RevisionWrite<'_> {
        self.writers.fetch_add(1, Ordering::SeqCst);
        RevisionWrite { revision: self }
    }

    /// The current revision, or `None` while a write is in progress.
    pub fn snapshot(&self) -> Option<u64> {
        let revision = self.revision.load(Ordering::SeqCst);
        (self.writers.load(Ordering::SeqCst) == 0).then_some(revision)
    }

    /// No write started or finished since `snapshot`. Never blocks.
    pub fn unchanged(&self, snapshot: u64) -> bool {
        self.writers.load(Ordering::SeqCst) == 0 && self.revision.load(Ordering::SeqCst) == snapshot
    }
}

impl Drop for RevisionWrite<'_> {
    fn drop(&mut self) {
        self.revision.revision.fetch_add(1, Ordering::SeqCst);
        self.revision.writers.fetch_sub(1, Ordering::SeqCst);
    }
}

pub static LLM_PREPROCESS_REVISION: ConfigRevision = ConfigRevision::new();

/// Prefix of the keychain accounts of the LLM preprocessing API key.
pub const LLM_PREPROCESS_API_KEY_ACCOUNT: &str = "llm_preprocess_api_key";

/// Keychain account of the LLM preprocessing key for `base_url`: the key is
/// bound to the endpoint's origin (`llm_preprocess_api_key:<hash>`), so a
/// key saved for one server can never be read for, or sent to, another.
/// `None` when `base_url` has no usable origin.
pub fn llm_preprocess_key_account(base_url: &str) -> Option<String> {
    use sha2::{Digest, Sha256};
    let origin = reqwest::Url::parse(base_url.trim()).ok()?.origin();
    if !origin.is_tuple() {
        return None;
    }
    // scheme://host[:port], lowercased, default port omitted.
    let digest = Sha256::digest(origin.ascii_serialization().as_bytes());
    let hash: String = digest[..16].iter().map(|b| format!("{b:02x}")).collect();
    Some(format!("{LLM_PREPROCESS_API_KEY_ACCOUNT}:{hash}"))
}

/// Conservative check on the raw text, for values the URL parser reads
/// differently or rejects: after an optional `scheme:` and any leading
/// slashes or backslashes, an `@` before the first slash, backslash, `?` or `#`
/// counts as userinfo (`a:b@h/v1`, `https:\\a:b@h`).
fn raw_userinfo(url: &str) -> bool {
    let rest = match url.find(':') {
        Some(i)
            if i > 0
                && url[..i]
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')) =>
        {
            &url[i + 1..]
        }
        _ => url,
    };
    let rest = rest.trim_start_matches(['/', '\\']);
    let authority = rest.split(['/', '\\', '?', '#']).next().unwrap_or("");
    authority.contains('@')
}

/// Whether `url` carries a user name or password, as the URL parser (the
/// one requests use) reads it, or by the raw check above.
pub fn url_has_userinfo(url: &str) -> bool {
    let url = url.trim();
    let parsed =
        reqwest::Url::parse(url).is_ok_and(|u| !u.username().is_empty() || u.password().is_some());
    parsed || raw_userinfo(url)
}

/// Removes a user name or password from the stored preprocessing URL
/// (saved by a build that only checked it while preprocessing was on).
/// When the parser finds the credentials they are removed and the rest
/// kept. A malformed or ambiguous value is cleared and preprocessing is
/// turned off. Returns whether anything changed.
pub fn scrub_preprocess_url_userinfo(settings: &mut serde_json::Value) -> bool {
    let Some(preprocess) = settings
        .get_mut("llm_preprocess")
        .and_then(|v| v.as_object_mut())
    else {
        return false;
    };
    let Some(url) = preprocess.get("base_url").and_then(|v| v.as_str()) else {
        return false;
    };
    if !url_has_userinfo(url) {
        return false;
    }
    let cleaned = reqwest::Url::parse(url.trim()).ok().and_then(|mut u| {
        u.set_username("").ok()?;
        u.set_password(None).ok()?;
        let s = u.to_string();
        (!url_has_userinfo(&s)).then_some(s)
    });
    match cleaned {
        Some(clean) => {
            preprocess.insert("base_url".into(), serde_json::Value::String(clean));
        }
        None => {
            preprocess.insert("base_url".into(), serde_json::Value::String(String::new()));
            preprocess.insert("enabled".into(), serde_json::Value::Bool(false));
        }
    }
    true
}

#[derive(Debug, PartialEq, Eq)]
pub enum LegacyKeyMigration {
    NothingToMigrate,
    MovedToKeychain,
    /// The keychain refused it; the plaintext copy is removed anyway.
    Dropped(String),
}

/// Moves an API key saved in plaintext by an earlier build
/// (`llm_preprocess.api_key` in the settings JSON) to the keychain, and
/// removes it from the JSON either way.
pub fn migrate_legacy_preprocess_key(
    settings: &mut serde_json::Value,
    secrets: &dyn crate::secrets::SecretBackend,
) -> LegacyKeyMigration {
    let Some(preprocess) = settings
        .get_mut("llm_preprocess")
        .and_then(|v| v.as_object_mut())
    else {
        return LegacyKeyMigration::NothingToMigrate;
    };
    let Some(legacy) = preprocess.remove("api_key") else {
        return LegacyKeyMigration::NothingToMigrate;
    };
    let Some(key) = legacy.as_str().filter(|k| !k.is_empty()) else {
        return LegacyKeyMigration::NothingToMigrate;
    };
    let account = preprocess
        .get("base_url")
        .and_then(|v| v.as_str())
        .and_then(llm_preprocess_key_account);
    let outcome = match account {
        None => LegacyKeyMigration::Dropped("no valid base_url to bind the key to".into()),
        Some(account) => match secrets.set(&account, key) {
            Ok(()) => LegacyKeyMigration::MovedToKeychain,
            Err(e) => LegacyKeyMigration::Dropped(e),
        },
    };
    if matches!(outcome, LegacyKeyMigration::Dropped(_)) {
        // Without its key the endpoint would be called unauthenticated (or
        // fail every chunk): turn preprocessing off until the key is entered.
        preprocess.insert("enabled".into(), serde_json::Value::Bool(false));
    }
    outcome
}

/// Runs the settings-file migrations that must happen before any typed
/// settings write (a typed write drops fields it does not know, such as a
/// plaintext key from an earlier build). Call first thing at startup.
pub fn migrate_settings_file(app: &AppHandle) {
    let _revision = LLM_PREPROCESS_REVISION.begin_write();
    let _guard = SETTINGS_WRITE_LOCK
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    let store = app
        .store(SETTINGS_STORE_PATH)
        .expect("Failed to initialize store");
    let Some(mut value) = store.get("settings") else {
        return;
    };
    let before = value.clone();
    if scrub_preprocess_url_userinfo(&mut value) {
        warn!("Removed a user name or password from the LLM preprocessing URL");
    }
    match migrate_legacy_preprocess_key(&mut value, crate::secrets::backend()) {
        LegacyKeyMigration::NothingToMigrate => {}
        LegacyKeyMigration::MovedToKeychain => {
            info!("Moved the LLM preprocessing API key to the system keychain")
        }
        LegacyKeyMigration::Dropped(e) => warn!(
            "Removed the plaintext LLM preprocessing API key and turned preprocessing off ({}). Enter the key again.",
            e
        ),
    }
    if value != before {
        store.set("settings", value);
        if let Err(e) = store.save() {
            warn!("Could not persist the migrated settings: {}", e);
        }
    }
}

/* still handy for composing the initial JSON in the store ------------- */
#[derive(Serialize, Deserialize, Debug, Clone, Type)]
pub struct AppSettings {
    pub bindings: HashMap<String, ShortcutBinding>,
    pub audio_feedback: bool,
    #[serde(default = "default_audio_feedback_volume")]
    pub audio_feedback_volume: f32,
    #[serde(default = "default_sound_theme")]
    pub sound_theme: SoundTheme,
    #[serde(default = "default_start_hidden")]
    pub start_hidden: bool,
    #[serde(default = "default_autostart_enabled")]
    pub autostart_enabled: bool,
    #[serde(default = "default_update_checks_enabled")]
    pub update_checks_enabled: bool,
    #[serde(default = "default_model")]
    pub selected_model: String,
    #[serde(default)]
    pub selected_output_device: Option<String>,
    /// The voice of versions before reading by language. Only the
    /// migration to [`AppSettings::primary_language`] reads it.
    #[serde(default)]
    pub selected_kokoro_voice: Option<String>,
    /// The reading language of versions before reading by language ("auto"
    /// or a tag). Only the migration reads it.
    #[serde(default)]
    pub selected_language: Option<String>,
    /// The main language of a read. `None` until the first start of a
    /// version with reading by language, which fills it (see
    /// [`initial_languages`]).
    #[serde(default)]
    pub primary_language: Option<Lang>,
    /// The Kokoro voice of the main language (`None`: the app picks one).
    #[serde(default)]
    pub primary_voice: Option<String>,
    /// The second language, detected passage by passage (`None`: none).
    #[serde(default)]
    pub secondary_language: Option<Lang>,
    /// The Kokoro voice of the second language (`None`: the app picks one).
    #[serde(default)]
    pub secondary_voice: Option<String>,
    #[serde(default = "default_show_close_button")]
    pub show_close_button: bool,
    #[serde(default = "default_overlay_position")]
    pub overlay_position: OverlayPosition,
    #[serde(default = "default_debug_mode")]
    pub debug_mode: bool,
    #[serde(default = "default_log_level")]
    pub log_level: LogLevel,
    #[serde(default)]
    pub model_unload_timeout: ModelUnloadTimeout,
    #[serde(default = "default_history_limit")]
    pub history_limit: usize,
    #[serde(
        default = "default_history_retention_period",
        alias = "recording_retention_period"
    )]
    pub history_retention_period: HistoryRetentionPeriod,
    #[serde(default = "default_app_language")]
    pub app_language: String,
    #[serde(default)]
    pub keyboard_implementation: KeyboardImplementation,
    #[serde(default = "default_show_tray_icon")]
    pub show_tray_icon: bool,
    #[serde(default = "default_tts_speed")]
    pub tts_speed: f32,
    #[serde(default = "default_tts_shorten_first_chunk")]
    pub tts_shorten_first_chunk: bool,
    /// When the last chunk of a read starts, go on with the text selected
    /// meanwhile (read cleanly, never through the clipboard).
    #[serde(default = "default_tts_continue_with_selection")]
    pub tts_continue_with_selection: bool,
    /// Spell out money, numbers, dates, ids and acronyms of each passage
    /// with its language's normalizer, for the languages that have one
    /// (see `normalizer`).
    #[serde(
        default = "default_text_normalizer_enabled",
        alias = "pt_br_normalizer_enabled"
    )]
    pub text_normalizer_enabled: bool,
    #[serde(default)]
    pub llm_preprocess: LlmPreprocessSettings,
    /// Keep LLM preprocessing results on disk, so reading the same text
    /// again does not call the LLM (see `preprocess::cache`).
    #[serde(default = "default_preprocess_cache_enabled")]
    pub preprocess_cache_enabled: bool,
    /// Highlight the word being read, besides the sentence. The backend
    /// times the words either way, so the history has them.
    #[serde(default = "default_word_highlight")]
    pub word_highlight: bool,
    /// When the reading window opens.
    #[serde(default)]
    pub reading_window_mode: ReadingWindowMode,
    /// How the word being read is lit.
    #[serde(default)]
    pub word_highlight_style: WordHighlightStyle,
    /// The color of the word highlight.
    #[serde(default)]
    pub word_highlight_color: WordHighlightColor,
    /// On macOS, draw the highlight over the text in the app it was
    /// selected from, when that app allows it (see `in_place`). Off, or
    /// where it cannot be drawn, the overlay shows the text.
    #[serde(default = "default_in_place_highlight")]
    pub in_place_highlight: bool,
}

fn default_in_place_highlight() -> bool {
    true
}

fn default_word_highlight() -> bool {
    true
}

fn default_preprocess_cache_enabled() -> bool {
    true
}

fn default_model() -> String {
    "".to_string()
}

fn default_start_hidden() -> bool {
    false
}

fn default_autostart_enabled() -> bool {
    false
}

fn default_update_checks_enabled() -> bool {
    true
}

fn default_overlay_position() -> OverlayPosition {
    #[cfg(target_os = "linux")]
    return OverlayPosition::None;
    #[cfg(not(target_os = "linux"))]
    return OverlayPosition::Bottom;
}

fn default_show_close_button() -> bool {
    true
}

fn default_debug_mode() -> bool {
    false
}

fn default_log_level() -> LogLevel {
    LogLevel::Debug
}

fn default_history_limit() -> usize {
    3
}

fn default_history_retention_period() -> HistoryRetentionPeriod {
    HistoryRetentionPeriod::PreserveLimit
}

fn default_audio_feedback_volume() -> f32 {
    1.0
}

fn default_sound_theme() -> SoundTheme {
    SoundTheme::Marimba
}

fn default_app_language() -> String {
    tauri_plugin_os::locale()
        .map(|l| l.replace('_', "-"))
        .unwrap_or_else(|| "en".to_string())
}

fn default_show_tray_icon() -> bool {
    true
}

fn default_tts_speed() -> f32 {
    1.0
}

fn default_tts_shorten_first_chunk() -> bool {
    true
}

fn default_text_normalizer_enabled() -> bool {
    true
}

/// The languages of a read and the voice chosen for each.
#[derive(Debug, Clone, PartialEq)]
pub struct LanguageChoice {
    pub languages: ReadLanguages,
    pub primary_voice: Option<String>,
    pub secondary_voice: Option<String>,
}

/// The languages a first start of reading by language sets, from the voice
/// chosen before (`voice`), the reading language chosen before (`language`,
/// "auto" for none) and the system's language (`locale`):
/// - a pt-BR voice reads pt-BR, with en-US second, read by the English
///   voice of the same gender;
/// - any other Kokoro voice reads its own language, with en-US second
///   unless it is already English;
/// - without a voice, the language chosen before or else the system's
///   language (pt-BR when the app has no voice for it), with en-US second
///   unless it is already English.
pub fn initial_languages(
    voice: Option<&str>,
    language: Option<&str>,
    locale: Option<&str>,
) -> LanguageChoice {
    let english_second = |primary: Lang, voice: Option<&str>| {
        if matches!(primary, Lang::EnUs | Lang::EnGb) {
            (None, None)
        } else {
            let english = match voice {
                Some(v) if v.chars().nth(1) == Some('m') => "am_michael",
                Some(_) => "af_heart",
                None => return (Some(Lang::EnUs), None),
            };
            (Some(Lang::EnUs), Some(english.to_string()))
        }
    };
    let voice = voice.map(str::trim).filter(|v| !v.is_empty());
    if let Some((voice, lang)) = voice.and_then(|v| Lang::of_voice(v).map(|l| (v, l))) {
        let (secondary, secondary_voice) = english_second(lang, Some(voice));
        return LanguageChoice {
            languages: ReadLanguages {
                primary: lang,
                secondary,
            },
            primary_voice: Some(voice.to_string()),
            secondary_voice,
        };
    }
    let chosen = language.filter(|l| *l != "auto").and_then(Lang::from_tag);
    let primary = chosen
        .or_else(|| locale.and_then(Lang::from_tag))
        .unwrap_or(Lang::PtBr);
    let (secondary, _) = english_second(primary, None);
    LanguageChoice {
        languages: ReadLanguages { primary, secondary },
        primary_voice: None,
        secondary_voice: None,
    }
}

impl AppSettings {
    /// The languages of a read, with their voices.
    pub fn read_languages(&self) -> LanguageChoice {
        match self.primary_language {
            Some(primary) => LanguageChoice {
                languages: ReadLanguages {
                    primary,
                    secondary: self.secondary_language.filter(|s| *s != primary),
                },
                primary_voice: self.primary_voice.clone(),
                secondary_voice: self.secondary_voice.clone(),
            },
            None => initial_languages(
                self.selected_kokoro_voice.as_deref(),
                self.selected_language.as_deref(),
                tauri_plugin_os::locale().as_deref(),
            ),
        }
    }

    /// Stores `choice` as the languages of a read.
    pub fn set_languages(&mut self, choice: LanguageChoice) {
        self.primary_language = Some(choice.languages.primary);
        self.primary_voice = choice.primary_voice;
        self.secondary_language = choice.languages.secondary;
        self.secondary_voice = choice.secondary_voice;
    }
}

fn default_tts_continue_with_selection() -> bool {
    true
}

pub const SETTINGS_STORE_PATH: &str = "settings_store.json";

/// The default shortcuts of a release build: (read aloud, play/pause).
fn release_default_shortcuts() -> (&'static str, &'static str) {
    if cfg!(target_os = "macos") {
        ("option+space", "option+p")
    } else if cfg!(any(target_os = "windows", target_os = "linux")) {
        ("ctrl+space", "alt+p")
    } else {
        ("alt+space", "alt+p")
    }
}

/// The default shortcuts of the dev app (`bun run tauri dev`), none of
/// them a release default, so a dev app running next to an installed
/// release never takes its reads. Only defaults: saved bindings stay.
fn dev_default_shortcuts() -> (&'static str, &'static str) {
    if cfg!(target_os = "macos") {
        ("ctrl+option+space", "ctrl+option+p")
    } else {
        ("ctrl+alt+space", "ctrl+alt+p")
    }
}

fn default_shortcuts(dev: bool) -> (&'static str, &'static str) {
    if dev {
        dev_default_shortcuts()
    } else {
        release_default_shortcuts()
    }
}

pub fn get_default_settings() -> AppSettings {
    let (default_shortcut, default_play_pause_binding) =
        default_shortcuts(crate::app_identity::is_dev());

    let mut bindings = HashMap::new();
    bindings.insert(
        "speak".to_string(),
        ShortcutBinding {
            id: "speak".to_string(),
            name: "Read Aloud Shortcut".to_string(),
            description: "Read the selected text aloud. Press again to stop.".to_string(),
            default_binding: default_shortcut.to_string(),
            current_binding: default_shortcut.to_string(),
        },
    );
    bindings.insert(
        "play_pause".to_string(),
        ShortcutBinding {
            id: "play_pause".to_string(),
            name: "Play/Pause Shortcut".to_string(),
            description: "Pause or resume speech playback.".to_string(),
            default_binding: default_play_pause_binding.to_string(),
            current_binding: "disabled".to_string(),
        },
    );

    AppSettings {
        bindings,
        audio_feedback: false,
        audio_feedback_volume: default_audio_feedback_volume(),
        sound_theme: default_sound_theme(),
        start_hidden: default_start_hidden(),
        autostart_enabled: default_autostart_enabled(),
        update_checks_enabled: default_update_checks_enabled(),
        selected_model: "".to_string(),
        selected_output_device: None,
        selected_kokoro_voice: None,
        selected_language: None,
        primary_language: None,
        primary_voice: None,
        secondary_language: None,
        secondary_voice: None,
        overlay_position: default_overlay_position(),
        debug_mode: false,
        log_level: default_log_level(),
        model_unload_timeout: ModelUnloadTimeout::Never,
        history_limit: default_history_limit(),
        history_retention_period: default_history_retention_period(),
        app_language: default_app_language(),
        keyboard_implementation: KeyboardImplementation::default(),
        show_tray_icon: default_show_tray_icon(),
        tts_speed: default_tts_speed(),
        tts_shorten_first_chunk: default_tts_shorten_first_chunk(),
        tts_continue_with_selection: default_tts_continue_with_selection(),
        text_normalizer_enabled: default_text_normalizer_enabled(),
        llm_preprocess: LlmPreprocessSettings::default(),
        preprocess_cache_enabled: default_preprocess_cache_enabled(),
        word_highlight: default_word_highlight(),
        reading_window_mode: ReadingWindowMode::default(),
        word_highlight_style: WordHighlightStyle::default(),
        word_highlight_color: WordHighlightColor::default(),
        in_place_highlight: default_in_place_highlight(),
        show_close_button: default_show_close_button(),
    }
}

/// Binding ids that earlier versions used and a migration renames. The
/// saved file drops them, or the migration would run again on every read
/// and overwrite the binding under its new id.
const LEGACY_BINDING_IDS: [&str; 1] = ["transcribe"];

/// Field names that earlier versions used and are read through a serde
/// alias. The saved file drops them, because the old and the new name
/// together are a duplicate field.
const LEGACY_FIELD_NAMES: [&str; 2] = ["pt_br_normalizer_enabled", "recording_retention_period"];

/// Parses stored settings. If the whole object doesn't parse, keeps every
/// field that does and uses the default for each field that doesn't.
/// Returns the settings and whether any field was reset.
fn parse_settings(stored: &Value) -> (AppSettings, bool) {
    if let Ok(settings) = AppSettings::deserialize(stored) {
        return (settings, false);
    }
    let Some(stored) = stored.as_object() else {
        warn!("Stored settings are not a JSON object, using defaults");
        return (get_default_settings(), true);
    };

    // Only the fields without a serde default start from the defaults, so a
    // field stored under an alias never meets its canonical name here.
    let defaults = to_object(&get_default_settings());
    let mut merged: Map<String, Value> = ["bindings", "audio_feedback"]
        .into_iter()
        .map(|key| (key.to_string(), defaults[key].clone()))
        .collect();
    let mut settings = get_default_settings();
    for (key, value) in stored {
        let value = if key == "bindings" {
            Value::Object(valid_bindings(value))
        } else {
            value.clone()
        };
        let mut candidate = merged.clone();
        candidate.insert(key.clone(), value);
        match AppSettings::deserialize(&Value::Object(candidate.clone())) {
            Ok(parsed) => {
                settings = parsed;
                merged = candidate;
            }
            Err(e) => warn!("Resetting setting `{key}` to its default: {e}"),
        }
    }
    (settings, true)
}

/// Returns the bindings that parse, so one bad entry doesn't reset the rest.
fn valid_bindings(value: &Value) -> Map<String, Value> {
    let Some(bindings) = value.as_object() else {
        return Map::new();
    };
    let mut valid = Map::new();
    for (id, binding) in bindings {
        if ShortcutBinding::deserialize(binding).is_ok() {
            valid.insert(id.clone(), binding.clone());
        } else {
            warn!("Ignoring invalid binding `{id}`");
        }
    }
    valid
}

/// Adds default bindings that are missing from `settings`. Returns whether
/// any were added.
fn add_missing_bindings(settings: &mut AppSettings) -> bool {
    let mut added = false;
    for (id, binding) in get_default_settings().bindings {
        if let Entry::Vacant(entry) = settings.bindings.entry(id) {
            debug!("Adding missing binding: {}", entry.key());
            entry.insert(binding);
            added = true;
        }
    }
    added
}

/// Merges `settings` into the stored object. Fields and bindings this version
/// doesn't know are kept, and so are unknown properties inside a binding and
/// inside `llm_preprocess`, so a newer version's settings survive a downgrade
/// and the upgrade back. Bindings that don't parse are dropped, because older
/// versions reset all settings when one doesn't, and so are the legacy names
/// a migration already moved.
fn merge_into_stored(stored: Option<Value>, settings: &AppSettings) -> Value {
    let mut merged = match stored {
        Some(Value::Object(map)) => map,
        _ => Map::new(),
    };
    for legacy in LEGACY_FIELD_NAMES {
        merged.remove(legacy);
    }
    let mut bindings = merged
        .remove("bindings")
        .map(|value| valid_bindings(&value))
        .unwrap_or_default();
    for legacy in LEGACY_BINDING_IDS {
        bindings.remove(legacy);
    }
    let mut fields = to_object(settings);
    if let Some(Value::Object(current)) = fields.remove("bindings") {
        for (id, binding) in current {
            let binding = merge_known_fields(bindings.remove(&id), binding, &[]);
            bindings.insert(id, binding);
        }
    }
    fields.insert("bindings".to_string(), Value::Object(bindings));
    if let Some(preprocess) = fields.remove("llm_preprocess") {
        // The plaintext key moved to the keychain and must not come back.
        let preprocess =
            merge_known_fields(merged.remove("llm_preprocess"), preprocess, &["api_key"]);
        fields.insert("llm_preprocess".to_string(), preprocess);
    }
    merged.extend(fields);
    Value::Object(merged)
}

/// Writes the fields of `current` over the `stored` object, so the
/// properties this version doesn't know survive, except the names in `drop`.
/// A `stored` value that is not an object is replaced.
fn merge_known_fields(stored: Option<Value>, current: Value, drop: &[&str]) -> Value {
    let (Some(Value::Object(mut stored)), Value::Object(current)) = (stored, &current) else {
        return current;
    };
    for name in drop {
        stored.remove(*name);
    }
    stored.extend(current.clone());
    Value::Object(stored)
}

fn to_object(settings: &AppSettings) -> Map<String, Value> {
    match serde_json::to_value(settings).expect("settings serialize to JSON") {
        Value::Object(map) => map,
        _ => unreachable!("AppSettings serializes to a JSON object"),
    }
}

pub fn load_or_create_app_settings(app: &AppHandle) -> AppSettings {
    let _guard = SETTINGS_WRITE_LOCK
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    let store = app
        .store(SETTINGS_STORE_PATH)
        .expect("Failed to initialize store");

    // The plaintext-key migration already ran in `migrate_settings_file`,
    // before any typed write.
    let Some(stored) = store.get("settings") else {
        let defaults = get_default_settings();
        store.set("settings", merge_into_stored(None, &defaults));
        return defaults;
    };

    let (settings, changed) = startup_settings(&stored);
    debug!("Found existing settings: {:?}", settings);
    if changed {
        store.set("settings", merge_into_stored(Some(stored), &settings));
    }
    settings
}

/// The settings the first read at startup returns for the stored object, and
/// whether it must write them back.
fn startup_settings(stored: &Value) -> (AppSettings, bool) {
    let (mut settings, repaired) = parse_settings(stored);
    // Before the write back, which would store the reset language as `null`
    // and make the next read run the first-start migration.
    let recovered = recover_primary_language(stored, &mut settings);
    let added = add_missing_bindings(&mut settings);
    (settings, repaired || recovered || added)
}

/// Applies the in-memory migrations. Returns whether one changed `settings`.
fn migrate_settings(settings: &mut AppSettings) -> bool {
    let mut dirty = false;

    // Migrate old "transcribe" binding ID to "speak"
    if settings.bindings.contains_key("transcribe") {
        if let Some(mut binding) = settings.bindings.remove("transcribe") {
            binding.id = "speak".to_string();
            settings.bindings.insert("speak".to_string(), binding);
        }
        dirty = true;
    }

    // Reading by language starts from the voice chosen before.
    if settings.primary_language.is_none() {
        let choice = initial_languages(
            settings.selected_kokoro_voice.as_deref(),
            settings.selected_language.as_deref(),
            tauri_plugin_os::locale().as_deref(),
        );
        settings.set_languages(choice);
        dirty = true;
    }

    dirty
}

/// Reads settings and applies in-memory migrations. Returns whether a
/// migration changed them (the caller persists that under the write lock).
fn load_settings(app: &AppHandle) -> (AppSettings, bool) {
    let store = app
        .store(SETTINGS_STORE_PATH)
        .expect("Failed to initialize store");

    settings_from_stored(store.get("settings").as_ref())
}

/// The settings a read returns for the stored object (`None`: no file yet),
/// with the in-memory migrations applied. Returns whether they changed it.
fn settings_from_stored(stored: Option<&Value>) -> (AppSettings, bool) {
    let mut settings = match stored {
        Some(stored) => parse_settings(stored).0,
        None => get_default_settings(),
    };
    let recovered = stored.is_some_and(|stored| recover_primary_language(stored, &mut settings));
    let migrated = migrate_settings(&mut settings);
    // After the migrations, so a renamed binding is not taken for a missing one.
    let added = add_missing_bindings(&mut settings);
    (settings, recovered || migrated || added)
}

/// A stored `primary_language` that doesn't parse was reset to `None`, which
/// is also how a file from before reading by language looks. The first-start
/// migration would then overwrite the voices and the second language the
/// user chose, so only the primary language is picked again: the language of
/// the primary voice, else the one the first start would pick. Returns
/// whether it was.
fn recover_primary_language(stored: &Value, settings: &mut AppSettings) -> bool {
    let was_stored = stored
        .get("primary_language")
        .is_some_and(|value| !value.is_null());
    if !was_stored || settings.primary_language.is_some() {
        return false;
    }
    let primary = settings
        .primary_voice
        .as_deref()
        .and_then(Lang::of_voice)
        .unwrap_or_else(|| {
            fallback_primary(
                settings.selected_kokoro_voice.as_deref(),
                settings.selected_language.as_deref(),
                tauri_plugin_os::locale().as_deref(),
                settings.secondary_language,
            )
        });
    warn!("Stored primary language is invalid, using {primary:?}");
    settings.primary_language = Some(primary);
    true
}

/// The primary language picked again without a primary voice: the first of
/// the legacy voice, the legacy language, the system's language and pt-BR
/// that detection tells apart from the kept second language, so the second
/// language is not dropped as a copy of the first. With none, en-US, or
/// pt-BR when the second language is English.
fn fallback_primary(
    voice: Option<&str>,
    language: Option<&str>,
    locale: Option<&str>,
    secondary: Option<Lang>,
) -> Lang {
    let apart = |lang: &Lang| secondary.is_none_or(|second| second.detected_apart_from(*lang));
    [
        voice.map(str::trim).and_then(Lang::of_voice),
        language.filter(|l| *l != "auto").and_then(Lang::from_tag),
        locale.and_then(Lang::from_tag),
        Some(Lang::PtBr),
    ]
    .into_iter()
    .flatten()
    .find(apart)
    .unwrap_or(
        if secondary.is_some_and(|s| !s.detected_apart_from(Lang::EnUs)) {
            Lang::PtBr
        } else {
            Lang::EnUs
        },
    )
}

pub fn get_settings(app: &AppHandle) -> AppSettings {
    let (settings, dirty) = load_settings(app);
    if dirty {
        update_settings(app, |_| ());
    }
    settings
}

/// Serializes every settings write. Writers never save a whole snapshot
/// they read earlier: a concurrent change to another field would be undone.
static SETTINGS_WRITE_LOCK: Mutex<()> = Mutex::new(());

fn save_settings(app: &AppHandle, settings: &AppSettings) {
    let store = app
        .store(SETTINGS_STORE_PATH)
        .expect("Failed to initialize store");

    let merged = merge_into_stored(store.get("settings"), settings);
    store.set("settings", merged);
}

/// Bumped, under the settings lock, by every write that changes
/// `selected_model`: the UI orders selection replies and current-model
/// reads by it instead of by when they arrive.
static SELECTION_REVISION: AtomicU64 = AtomicU64::new(0);

/// Transactional settings change: read, apply `change`, write, all under one
/// global lock. The only way to write settings.
pub fn update_settings<R>(app: &AppHandle, change: impl FnOnce(&mut AppSettings) -> R) -> R {
    update_with(
        &SETTINGS_WRITE_LOCK,
        || load_settings(app).0,
        |settings| save_settings(app, settings),
        |settings| tracking_selection(&SELECTION_REVISION, settings, change),
    )
}

/// Runs `change`, bumping `revision` if it changed the selected model.
fn tracking_selection<R>(
    revision: &AtomicU64,
    settings: &mut AppSettings,
    change: impl FnOnce(&mut AppSettings) -> R,
) -> R {
    let before = settings.selected_model.clone();
    let result = change(settings);
    if settings.selected_model != before {
        revision.fetch_add(1, Ordering::SeqCst);
    }
    result
}

/// The selected model and its revision, read together under the settings
/// lock (no write lands in between).
pub fn selection_snapshot(app: &AppHandle) -> (String, u64) {
    let _guard = SETTINGS_WRITE_LOCK
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    (
        load_settings(app).0.selected_model,
        SELECTION_REVISION.load(Ordering::SeqCst),
    )
}

/// Reads the settings without the write lock and without writing back
/// defaults: for hot paths that must not wait behind a settings write.
pub fn peek_settings(app: &AppHandle) -> AppSettings {
    load_settings(app).0
}

/// Read-modify-write core of [`update_settings`], generic over the store so
/// the locking is unit-tested.
fn update_with<S, R>(
    lock: &Mutex<()>,
    load: impl FnOnce() -> S,
    save: impl FnOnce(&S),
    change: impl FnOnce(&mut S) -> R,
) -> R {
    let _guard = lock.lock().unwrap_or_else(|p| p.into_inner());
    let mut settings = load();
    let result = change(&mut settings);
    save(&settings);
    result
}

/// Store key of the pronunciation dictionary, kept apart from the `settings`
/// object so that settings writes never race with dictionary edits and a
/// broken dictionary never resets the other settings.
const PRONUNCIATION_RULES_KEY: &str = "pronunciation_rules";

/// Serializes read-modify-write of the dictionary.
static PRONUNCIATION_RULES_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub fn get_pronunciation_rules(app: &AppHandle) -> Vec<PronunciationRule> {
    let store = app
        .store(SETTINGS_STORE_PATH)
        .expect("Failed to initialize store");
    store
        .get(PRONUNCIATION_RULES_KEY)
        .map(crate::pronunciation::rules_from_json)
        .unwrap_or_default()
}

/// Run `mutate` on the stored dictionary and save the result, atomically with
/// respect to other dictionary mutations. Nothing is saved if `mutate` fails.
pub fn mutate_pronunciation_rules<R>(
    app: &AppHandle,
    mutate: impl FnOnce(&mut Vec<PronunciationRule>) -> Result<R, String>,
) -> Result<R, String> {
    let _guard = PRONUNCIATION_RULES_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut rules = get_pronunciation_rules(app);
    let result = mutate(&mut rules)?;
    let store = app
        .store(SETTINGS_STORE_PATH)
        .expect("Failed to initialize store");
    store.set(
        PRONUNCIATION_RULES_KEY,
        serde_json::to_value(&rules).map_err(|e| e.to_string())?,
    );
    Ok(result)
}

pub fn get_bindings(app: &AppHandle) -> HashMap<String, ShortcutBinding> {
    let settings = get_settings(app);

    settings.bindings
}

pub fn get_stored_binding(app: &AppHandle, id: &str) -> ShortcutBinding {
    let bindings = get_bindings(app);

    let binding = bindings.get(id).unwrap().clone();

    binding
}

pub fn get_history_limit(app: &AppHandle) -> usize {
    let settings = get_settings(app);
    settings.history_limit
}

pub fn get_history_retention_period(app: &AppHandle) -> HistoryRetentionPeriod {
    let settings = get_settings(app);
    settings.history_retention_period
}

#[cfg(test)]
mod tests {
    #[test]
    fn dev_default_shortcuts_never_take_a_release_default() {
        let (release_speak, release_play_pause) = super::release_default_shortcuts();
        let (dev_speak, dev_play_pause) = super::dev_default_shortcuts();
        for dev in [dev_speak, dev_play_pause] {
            assert_ne!(dev, release_speak);
            assert_ne!(dev, release_play_pause);
        }
    }

    #[test]
    fn the_dev_app_defaults_to_the_dev_shortcuts() {
        assert_eq!(
            super::default_shortcuts(true),
            super::dev_default_shortcuts()
        );
        assert_eq!(
            super::default_shortcuts(false),
            super::release_default_shortcuts()
        );
        // Outside the dev app (tests never set its identifier): the release ones.
        let defaults = super::get_default_settings();
        let expected = super::release_default_shortcuts();
        assert_eq!(defaults.bindings["speak"].default_binding, expected.0);
        assert_eq!(defaults.bindings["speak"].current_binding, expected.0);
        assert_eq!(defaults.bindings["play_pause"].default_binding, expected.1);
    }

    use super::*;

    const ALL_TIMEOUTS: [ModelUnloadTimeout; 8] = [
        ModelUnloadTimeout::Never,
        ModelUnloadTimeout::Immediately,
        ModelUnloadTimeout::Min2,
        ModelUnloadTimeout::Min5,
        ModelUnloadTimeout::Min10,
        ModelUnloadTimeout::Min15,
        ModelUnloadTimeout::Hour1,
        ModelUnloadTimeout::Sec5,
    ];

    #[test]
    fn model_unload_timeout_round_trips_through_json() {
        for timeout in ALL_TIMEOUTS {
            let wire = serde_json::to_value(timeout).unwrap();
            let parsed: ModelUnloadTimeout = serde_json::from_value(wire).unwrap();
            assert_eq!(parsed, timeout);
        }
    }

    #[test]
    fn model_unload_timeout_durations() {
        assert_eq!(ModelUnloadTimeout::Never.to_seconds(), None);
        assert_eq!(ModelUnloadTimeout::Immediately.to_seconds(), Some(0));
        assert_eq!(ModelUnloadTimeout::Sec5.to_seconds(), Some(5));
        assert_eq!(ModelUnloadTimeout::Min2.to_seconds(), Some(120));
        assert_eq!(ModelUnloadTimeout::Min15.to_seconds(), Some(900));
        assert_eq!(ModelUnloadTimeout::Hour1.to_seconds(), Some(3600));
    }

    #[test]
    fn default_settings_round_trip_through_json() {
        let defaults = get_default_settings();
        let json = serde_json::to_value(&defaults).unwrap();
        let parsed: AppSettings = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(serde_json::to_value(&parsed).unwrap(), json);
        assert_eq!(parsed.model_unload_timeout, ModelUnloadTimeout::Never);
        assert!(parsed.bindings.contains_key("speak"));
    }

    #[test]
    fn every_model_unload_timeout_survives_settings_round_trip() {
        for timeout in ALL_TIMEOUTS {
            let mut settings = get_default_settings();
            settings.model_unload_timeout = timeout;
            let json = serde_json::to_value(&settings).unwrap();
            let parsed: AppSettings = serde_json::from_value(json).unwrap();
            assert_eq!(parsed.model_unload_timeout, timeout);
        }
    }

    #[test]
    fn settings_missing_newer_fields_fall_back_to_defaults() {
        let defaults = get_default_settings();
        let minimal = serde_json::json!({
            "bindings": serde_json::to_value(&defaults.bindings).unwrap(),
            "audio_feedback": false,
        });
        let parsed: AppSettings = serde_json::from_value(minimal).unwrap();
        assert_eq!(parsed.model_unload_timeout, ModelUnloadTimeout::Never);
        assert_eq!(parsed.selected_model, defaults.selected_model);
        assert_eq!(parsed.tts_speed, defaults.tts_speed);
        assert_eq!(
            parsed.tts_shorten_first_chunk,
            defaults.tts_shorten_first_chunk
        );
        assert!(parsed.tts_continue_with_selection);
        assert!(parsed.text_normalizer_enabled);
        assert_eq!(parsed.history_limit, defaults.history_limit);
    }

    /// The normalizer switch keeps its value under its new name.
    #[test]
    fn the_pt_br_normalizer_switch_becomes_the_text_normalizer_switch() {
        let parsed: AppSettings = serde_json::from_value(serde_json::json!({
            "bindings": {},
            "audio_feedback": false,
            "pt_br_normalizer_enabled": false,
        }))
        .unwrap();
        assert!(!parsed.text_normalizer_enabled);
    }

    #[test]
    fn the_first_start_takes_the_languages_from_the_voice_chosen_before() {
        use crate::language::{Lang, ReadLanguages};
        let choice = initial_languages(Some("pf_dora"), None, Some("en-US"));
        assert_eq!(
            choice.languages,
            ReadLanguages::pair(Lang::PtBr, Lang::EnUs)
        );
        assert_eq!(choice.primary_voice.as_deref(), Some("pf_dora"));
        assert_eq!(choice.secondary_voice.as_deref(), Some("af_heart"));
        let choice = initial_languages(Some("pm_rafael"), None, None);
        assert_eq!(choice.secondary_voice.as_deref(), Some("am_michael"));
        let choice = initial_languages(Some("ff_siwis"), None, Some("pt-BR"));
        assert_eq!(choice.languages, ReadLanguages::pair(Lang::Fr, Lang::EnUs));
        let choice = initial_languages(Some("bm_george"), None, Some("pt-BR"));
        assert_eq!(choice.languages, ReadLanguages::only(Lang::EnGb));
        assert_eq!(choice.primary_voice.as_deref(), Some("bm_george"));
        // No voice chosen: the system's language, pt-BR when the app has
        // no voice for it.
        let choice = initial_languages(None, None, Some("es_ES"));
        assert_eq!(choice.languages, ReadLanguages::pair(Lang::Es, Lang::EnUs));
        assert_eq!(choice.primary_voice, None);
        let choice = initial_languages(None, None, Some("de-DE"));
        assert_eq!(
            choice.languages,
            ReadLanguages::pair(Lang::PtBr, Lang::EnUs)
        );
        let choice = initial_languages(None, None, Some("en-US"));
        assert_eq!(choice.languages, ReadLanguages::only(Lang::EnUs));
        // The reading language chosen before wins over the system's.
        let choice = initial_languages(None, Some("fr"), Some("en-US"));
        assert_eq!(choice.languages, ReadLanguages::pair(Lang::Fr, Lang::EnUs));
        let choice = initial_languages(None, Some("auto"), Some("es-ES"));
        assert_eq!(choice.languages.primary, Lang::Es);
        // Cantonese was read in Mandarin.
        let choice = initial_languages(None, Some("yue"), Some("en-US"));
        assert_eq!(choice.languages.primary, Lang::Zh);
        // A voice the app cannot place counts as no voice.
        let choice = initial_languages(Some("ryan"), None, Some("pt-BR"));
        assert_eq!(
            choice.languages,
            ReadLanguages::pair(Lang::PtBr, Lang::EnUs)
        );
        assert_eq!(choice.primary_voice, None);
    }

    #[test]
    fn languages_are_stored_as_tags() {
        use crate::language::Lang;
        let mut settings = get_default_settings();
        settings.primary_language = Some(Lang::PtBr);
        settings.secondary_language = Some(Lang::EnUs);
        let json = serde_json::to_value(&settings).unwrap();
        assert_eq!(json["primary_language"], "pt-BR");
        assert_eq!(json["secondary_language"], "en-US");
        let back: AppSettings = serde_json::from_value(json).unwrap();
        assert_eq!(back.read_languages().languages.secondary, Some(Lang::EnUs));
    }

    #[test]
    fn only_a_change_of_the_selected_model_bumps_the_selection_revision() {
        let revision = AtomicU64::new(7);
        let mut settings = get_default_settings();
        settings.selected_model = "kokoro".into();
        tracking_selection(&revision, &mut settings, |s| s.tts_speed = 1.5);
        tracking_selection(&revision, &mut settings, |s| {
            s.selected_model = "kokoro".into()
        });
        assert_eq!(revision.load(Ordering::SeqCst), 7);
        tracking_selection(&revision, &mut settings, |s| {
            s.selected_model = "remote".into()
        });
        assert_eq!(revision.load(Ordering::SeqCst), 8);
        assert_eq!(settings.selected_model, "remote");
    }

    #[test]
    fn malformed_pronunciation_rules_inside_settings_do_not_reset_them() {
        // The dictionary lives under its own store key. A broken copy left
        // inside the settings object must not make the settings fall back to
        // defaults.
        let stored = r#"{
            "bindings": {},
            "audio_feedback": true,
            "tts_speed": 1.4,
            "selected_kokoro_voice": "pf_dora",
            "pronunciation_rules": null
        }"#;
        let parsed: AppSettings = serde_json::from_str(stored).unwrap();
        assert!(parsed.audio_feedback);
        assert_eq!(parsed.tts_speed, 1.4);
        assert_eq!(parsed.selected_kokoro_voice.as_deref(), Some("pf_dora"));

        let stored = r#"{
            "bindings": {},
            "audio_feedback": true,
            "pronunciation_rules": [{"id": "1", "term": "GitHub"}]
        }"#;
        let parsed: AppSettings = serde_json::from_str(stored).unwrap();
        assert!(parsed.audio_feedback);
    }

    #[test]
    fn model_unload_timeout_wire_names_match_typescript_bindings() {
        let cases = [
            (ModelUnloadTimeout::Never, "never"),
            (ModelUnloadTimeout::Immediately, "immediately"),
            (ModelUnloadTimeout::Min2, "min_2"),
            (ModelUnloadTimeout::Min5, "min_5"),
            (ModelUnloadTimeout::Min10, "min_10"),
            (ModelUnloadTimeout::Min15, "min_15"),
            (ModelUnloadTimeout::Hour1, "hour_1"),
            (ModelUnloadTimeout::Sec5, "sec_5"),
        ];
        let bindings = include_str!("../../src/bindings.ts");
        for (timeout, wire) in cases {
            assert_eq!(serde_json::to_value(timeout).unwrap(), wire);
            let parsed: ModelUnloadTimeout =
                serde_json::from_value(serde_json::json!(wire)).unwrap();
            assert_eq!(parsed, timeout);
            assert!(
                bindings.contains(&format!("\"{wire}\"")),
                "{wire} missing from bindings.ts"
            );
        }
    }

    #[test]
    fn model_unload_timeout_accepts_legacy_names() {
        for (legacy, expected) in [
            ("min2", ModelUnloadTimeout::Min2),
            ("min5", ModelUnloadTimeout::Min5),
            ("min10", ModelUnloadTimeout::Min10),
            ("min15", ModelUnloadTimeout::Min15),
            ("hour1", ModelUnloadTimeout::Hour1),
            ("sec5", ModelUnloadTimeout::Sec5),
        ] {
            let parsed: ModelUnloadTimeout =
                serde_json::from_value(serde_json::json!(legacy)).unwrap();
            assert_eq!(parsed, expected);
        }
    }

    #[test]
    fn model_unload_timeout_survives_settings_round_trip() {
        let mut settings = get_default_settings();
        settings.model_unload_timeout = ModelUnloadTimeout::Min5;
        let json = serde_json::to_value(&settings).unwrap();
        assert_eq!(json["model_unload_timeout"], "min_5");
        let parsed: AppSettings = serde_json::from_value(json).unwrap();
        assert_eq!(parsed.model_unload_timeout, ModelUnloadTimeout::Min5);
    }

    #[test]
    fn settings_dumps_redact_the_preprocessing_endpoint() {
        let mut settings = get_default_settings();
        settings.llm_preprocess.base_url =
            "https://llm.example.com/v1/tenant-x?token=s3cret".into();
        for dump in [
            format!("{:?}", settings),
            format!("{:?}", settings.llm_preprocess),
        ] {
            assert!(!dump.contains("s3cret"), "{dump}");
            assert!(!dump.contains("tenant-x"), "{dump}");
            assert!(dump.contains("https://llm.example.com"), "{dump}");
        }
    }

    #[test]
    fn redacted_origin_keeps_only_scheme_host_and_port() {
        assert_eq!(
            redact_url("http://127.0.0.1:8080/v1?k=x"),
            "http://127.0.0.1:8080"
        );
        assert_eq!(
            redact_url("https://user:pw@llm.example.com/v1"),
            "https://llm.example.com"
        );
        assert_eq!(redact_url("not a url ?k=s3cret"), "<invalid url>");
        assert_eq!(redact_url(""), "");
    }

    #[test]
    fn startup_scrubs_credentials_from_the_stored_url() {
        fn scrubbed(url: &str) -> Option<(String, bool)> {
            let mut json = serde_json::json!({
                "llm_preprocess": {"enabled": true, "model": "m", "base_url": url}
            });
            scrub_preprocess_url_userinfo(&mut json).then(|| {
                (
                    json["llm_preprocess"]["base_url"]
                        .as_str()
                        .unwrap()
                        .to_string(),
                    json["llm_preprocess"]["enabled"].as_bool().unwrap(),
                )
            })
        }
        // The parser finds the credentials: removed, the rest kept.
        assert_eq!(
            scrubbed("https://user:pw@llm.example.com:8443/v1?x=1"),
            Some(("https://llm.example.com:8443/v1?x=1".into(), true))
        );
        for url in ["https:///a:b@h/v1", "https:\\\\a:b@h/v1", "HTTPS://a@h/v1"] {
            let (clean, _) = scrubbed(url).unwrap_or_else(|| panic!("{url} not scrubbed"));
            assert!(!clean.contains('@'), "{url} -> {clean}");
            assert!(!url_has_userinfo(&clean), "{url} -> {clean}");
        }
        // Malformed or ambiguous: cleared and turned off.
        assert_eq!(scrubbed("a:b@h/v1"), Some((String::new(), false)));
        assert_eq!(
            scrubbed("user:pw@llm.example.com/v1"),
            Some((String::new(), false))
        );
        assert_eq!(scrubbed("https://llm.example.com/v1?q=a@b"), None);
    }

    #[test]
    fn config_revision_detects_writes_without_blocking() {
        let rev = ConfigRevision::new();
        let before = rev.snapshot().expect("no write in progress");
        assert!(rev.unchanged(before));
        {
            let _write = rev.begin_write();
            // A write in progress: no coherent snapshot, and an earlier one
            // is no longer valid.
            assert!(rev.snapshot().is_none());
            assert!(!rev.unchanged(before));
        }
        // A write that started and finished in between is detected too.
        assert!(!rev.unchanged(before));
        let after = rev.snapshot().unwrap();
        assert!(rev.unchanged(after));
    }

    #[test]
    fn api_key_is_never_serialized_into_settings() {
        let json = serde_json::to_value(get_default_settings()).unwrap();
        assert!(json["llm_preprocess"].get("api_key").is_none());
    }

    #[test]
    fn legacy_plaintext_key_moves_to_the_keychain() {
        use crate::secrets::testing::MemoryBackend;
        let secrets = MemoryBackend::default();
        let mut json = serde_json::json!({
            "llm_preprocess": {"enabled": true, "api_key": "sk-old", "model": "m",
                               "base_url": "https://llm.example.com/v1"}
        });
        assert_eq!(
            migrate_legacy_preprocess_key(&mut json, &secrets),
            LegacyKeyMigration::MovedToKeychain
        );
        let account = llm_preprocess_key_account("https://llm.example.com/v1").unwrap();
        assert_eq!(secrets.value(&account).as_deref(), Some("sk-old"));
        assert!(json["llm_preprocess"].get("api_key").is_none());
        assert_eq!(json["llm_preprocess"]["model"], "m");
        assert_eq!(json["llm_preprocess"]["enabled"], true);
    }

    #[test]
    fn legacy_key_is_removed_and_preprocessing_disabled_if_the_keychain_fails() {
        use crate::secrets::testing::FailingBackend;
        let mut json = serde_json::json!({"llm_preprocess": {
            "enabled": true, "api_key": "sk-old", "base_url": "https://llm.example.com/v1"}});
        assert!(matches!(
            migrate_legacy_preprocess_key(&mut json, &FailingBackend),
            LegacyKeyMigration::Dropped(_)
        ));
        assert!(json["llm_preprocess"].get("api_key").is_none());
        assert_eq!(json["llm_preprocess"]["enabled"], false);
    }

    #[test]
    fn legacy_key_without_a_valid_endpoint_is_dropped() {
        use crate::secrets::testing::MemoryBackend;
        let secrets = MemoryBackend::default();
        let mut json =
            serde_json::json!({"llm_preprocess": {"enabled": true, "api_key": "sk-old"}});
        assert!(matches!(
            migrate_legacy_preprocess_key(&mut json, &secrets),
            LegacyKeyMigration::Dropped(_)
        ));
        assert!(secrets.values.lock().unwrap().is_empty());
        assert_eq!(json["llm_preprocess"]["enabled"], false);
    }

    #[test]
    fn key_account_is_bound_to_the_endpoint_origin() {
        let a = llm_preprocess_key_account("https://a.example.com/v1").unwrap();
        let b = llm_preprocess_key_account("https://b.example.com/v1").unwrap();
        assert_ne!(a, b);
        assert!(a.starts_with("llm_preprocess_api_key:"), "{a}");
        // Same origin, whatever the path, query, case or default port.
        assert_eq!(
            llm_preprocess_key_account("https://A.example.com:443/other?x=1").unwrap(),
            a
        );
        assert_ne!(
            llm_preprocess_key_account("http://a.example.com/v1").unwrap(),
            a,
            "scheme is part of the origin"
        );
        assert!(llm_preprocess_key_account("").is_none());
        assert!(llm_preprocess_key_account("not a url").is_none());
    }

    #[test]
    fn settings_without_a_legacy_key_are_untouched() {
        use crate::secrets::testing::MemoryBackend;
        let secrets = MemoryBackend::default();
        for original in [
            serde_json::json!({"llm_preprocess": {"enabled": false}}),
            serde_json::json!({"llm_preprocess": {"api_key": null}}),
            serde_json::json!({"audio_feedback": true}),
        ] {
            let mut json = original.clone();
            let outcome = migrate_legacy_preprocess_key(&mut json, &secrets);
            assert_eq!(outcome, LegacyKeyMigration::NothingToMigrate);
            assert!(secrets.value(LLM_PREPROCESS_API_KEY_ACCOUNT).is_none());
        }
    }

    #[test]
    fn concurrent_updates_of_different_fields_both_persist() {
        use std::sync::Arc;
        use std::thread;
        use std::time::Duration;

        let lock = Arc::new(Mutex::new(()));
        let store = Arc::new(Mutex::new(get_default_settings()));
        let update = |change: fn(&mut AppSettings)| {
            let lock = Arc::clone(&lock);
            let store = Arc::clone(&store);
            thread::spawn(move || {
                update_with(
                    &lock,
                    || {
                        let snapshot = store.lock().unwrap().clone();
                        // Both writers read before either saves, without the lock.
                        thread::sleep(Duration::from_millis(50));
                        snapshot
                    },
                    |s| *store.lock().unwrap() = s.clone(),
                    change,
                )
            })
        };
        let a = update(|s| s.selected_model = "remote".into());
        let b = update(|s| s.llm_preprocess.enabled = true);
        a.join().unwrap();
        b.join().unwrap();
        let saved = store.lock().unwrap().clone();
        assert_eq!(saved.selected_model, "remote");
        assert!(saved.llm_preprocess.enabled);
    }

    #[test]
    fn llm_preprocess_is_off_by_default_and_missing_fields_get_defaults() {
        let defaults = get_default_settings();
        assert!(!defaults.llm_preprocess.enabled);
        assert_eq!(defaults.llm_preprocess.timeout_ms, 8000);
        assert!(defaults.llm_preprocess.system_prompt.is_none());

        // Settings written before this feature have no llm_preprocess key.
        let minimal = serde_json::json!({
            "bindings": serde_json::to_value(&defaults.bindings).unwrap(),
            "audio_feedback": false,
        });
        let parsed: AppSettings = serde_json::from_value(minimal).unwrap();
        assert_eq!(parsed.llm_preprocess, LlmPreprocessSettings::default());

        // A partial object keeps what it has and defaults the rest.
        let partial: LlmPreprocessSettings = serde_json::from_value(serde_json::json!({
            "enabled": true,
            "model": "qwen",
        }))
        .unwrap();
        assert!(partial.enabled);
        assert_eq!(partial.model, "qwen");
        assert_eq!(partial.timeout_ms, 8000);
    }

    #[test]
    fn parses_unload_timeout_setting_from_either_form() {
        assert_eq!(
            ModelUnloadTimeout::from_setting_value("min_5").unwrap(),
            ModelUnloadTimeout::Min5
        );
        assert_eq!(
            ModelUnloadTimeout::from_setting_value("min5").unwrap(),
            ModelUnloadTimeout::Min5
        );
        assert!(ModelUnloadTimeout::from_setting_value("min3").is_err());
    }

    fn stored_defaults() -> Value {
        let mut settings = get_default_settings();
        settings.primary_language = Some(Lang::PtBr);
        serde_json::to_value(settings).unwrap()
    }

    #[test]
    fn one_corrupt_field_keeps_the_others() {
        let mut stored = stored_defaults();
        stored["tts_speed"] = serde_json::json!(1.5);
        stored["primary_voice"] = serde_json::json!("pf_dora");
        stored["llm_preprocess"]["enabled"] = serde_json::json!(true);
        stored["overlay_position"] = serde_json::json!("sideways");
        stored["history_limit"] = serde_json::json!("many");
        let (settings, repaired) = parse_settings(&stored);
        assert!(repaired);
        assert_eq!(settings.tts_speed, 1.5);
        assert_eq!(settings.primary_language, Some(Lang::PtBr));
        assert_eq!(settings.primary_voice.as_deref(), Some("pf_dora"));
        assert!(settings.llm_preprocess.enabled);
        assert_eq!(settings.overlay_position, default_overlay_position());
        assert_eq!(settings.history_limit, default_history_limit());
    }

    #[test]
    fn reading_settings_default_to_word_highlight_on_and_manual_window() {
        let defaults = get_default_settings();
        assert!(defaults.word_highlight);
        assert_eq!(defaults.reading_window_mode, ReadingWindowMode::Manual);
        // A file from before these settings gets the same defaults.
        let mut stored = stored_defaults();
        let fields = stored.as_object_mut().unwrap();
        fields.remove("word_highlight");
        fields.remove("reading_window_mode");
        let (settings, repaired) = parse_settings(&stored);
        assert!(!repaired);
        assert!(settings.word_highlight);
        assert_eq!(settings.reading_window_mode, ReadingWindowMode::Manual);
    }

    #[test]
    fn reading_settings_round_trip_with_their_wire_names() {
        for (mode, wire) in [
            (ReadingWindowMode::Manual, "manual"),
            (ReadingWindowMode::KeepOpen, "keep_open"),
            (ReadingWindowMode::AutoLong, "auto_long"),
        ] {
            let mut stored = stored_defaults();
            stored["word_highlight"] = serde_json::json!(false);
            stored["reading_window_mode"] = serde_json::json!(wire);
            let (settings, repaired) = parse_settings(&stored);
            assert!(!repaired);
            assert!(!settings.word_highlight);
            assert_eq!(settings.reading_window_mode, mode);
            let saved = merge_into_stored(Some(stored), &settings);
            assert_eq!(saved["reading_window_mode"], wire);
            assert_eq!(saved["word_highlight"], false);
        }
    }

    #[test]
    fn an_invalid_reading_setting_resets_alone() {
        let mut stored = stored_defaults();
        stored["tts_speed"] = serde_json::json!(1.5);
        stored["word_highlight"] = serde_json::json!(false);
        stored["reading_window_mode"] = serde_json::json!("always");
        let (settings, repaired) = parse_settings(&stored);
        assert!(repaired);
        assert_eq!(settings.reading_window_mode, ReadingWindowMode::Manual);
        assert!(!settings.word_highlight);
        assert_eq!(settings.tts_speed, 1.5);

        stored["reading_window_mode"] = serde_json::json!("keep_open");
        stored["word_highlight"] = serde_json::json!("yes");
        let (settings, repaired) = parse_settings(&stored);
        assert!(repaired);
        assert!(settings.word_highlight);
        assert_eq!(settings.reading_window_mode, ReadingWindowMode::KeepOpen);
        assert_eq!(settings.tts_speed, 1.5);
    }

    #[test]
    fn the_reading_window_mode_command_value_is_checked() {
        assert_eq!(
            ReadingWindowMode::from_setting_value("keep_open").unwrap(),
            ReadingWindowMode::KeepOpen
        );
        assert!(ReadingWindowMode::from_setting_value("keepOpen").is_err());
        assert!(ReadingWindowMode::from_setting_value("").is_err());
        let auto_long = ReadingWindowMode::from_setting_value("auto_long");
        if cfg!(target_os = "windows") {
            assert!(auto_long.is_err());
        } else {
            assert_eq!(auto_long.unwrap(), ReadingWindowMode::AutoLong);
        }
    }

    const HIGHLIGHT_COLORS: [(WordHighlightColor, &str); 6] = [
        (WordHighlightColor::Blue, "blue"),
        (WordHighlightColor::Yellow, "yellow"),
        (WordHighlightColor::Green, "green"),
        (WordHighlightColor::Pink, "pink"),
        (WordHighlightColor::Orange, "orange"),
        (WordHighlightColor::Purple, "purple"),
    ];

    #[test]
    fn the_in_place_highlight_defaults_on_and_keeps_an_off_value() {
        assert!(get_default_settings().in_place_highlight);
        // A file from before the setting gets it on.
        let mut stored = stored_defaults();
        stored.as_object_mut().unwrap().remove("in_place_highlight");
        let (settings, repaired) = parse_settings(&stored);
        assert!(!repaired);
        assert!(settings.in_place_highlight);
        stored["in_place_highlight"] = serde_json::json!(false);
        let (settings, _) = parse_settings(&stored);
        assert!(!settings.in_place_highlight);
        assert_eq!(
            merge_into_stored(Some(stored), &settings)["in_place_highlight"],
            false
        );
        // A value of the wrong type resets alone.
        let mut stored = stored_defaults();
        stored["in_place_highlight"] = serde_json::json!("no");
        stored["word_highlight"] = serde_json::json!(false);
        let (settings, repaired) = parse_settings(&stored);
        assert!(repaired);
        assert!(settings.in_place_highlight);
        assert!(!settings.word_highlight);
    }

    #[test]
    fn the_highlight_look_defaults_to_a_yellow_underline() {
        let defaults = get_default_settings();
        assert_eq!(defaults.word_highlight_style, WordHighlightStyle::Underline);
        assert_eq!(defaults.word_highlight_color, WordHighlightColor::Yellow);
        // A file from before these settings gets the same defaults.
        let mut stored = stored_defaults();
        let fields = stored.as_object_mut().unwrap();
        fields.remove("word_highlight_style");
        fields.remove("word_highlight_color");
        let (settings, repaired) = parse_settings(&stored);
        assert!(!repaired);
        assert_eq!(settings.word_highlight_style, WordHighlightStyle::Underline);
        assert_eq!(settings.word_highlight_color, WordHighlightColor::Yellow);
    }

    #[test]
    fn the_highlight_look_round_trips_with_its_wire_names() {
        for (style, style_wire) in [
            (WordHighlightStyle::Underline, "underline"),
            (WordHighlightStyle::Marker, "marker"),
        ] {
            for (color, color_wire) in HIGHLIGHT_COLORS {
                let mut stored = stored_defaults();
                stored["word_highlight_style"] = serde_json::json!(style_wire);
                stored["word_highlight_color"] = serde_json::json!(color_wire);
                let (settings, repaired) = parse_settings(&stored);
                assert!(!repaired);
                assert_eq!(settings.word_highlight_style, style);
                assert_eq!(settings.word_highlight_color, color);
                let saved = merge_into_stored(Some(stored), &settings);
                assert_eq!(saved["word_highlight_style"], style_wire);
                assert_eq!(saved["word_highlight_color"], color_wire);
            }
        }
    }

    #[test]
    fn an_invalid_highlight_look_resets_alone() {
        let mut stored = stored_defaults();
        stored["tts_speed"] = serde_json::json!(1.5);
        stored["word_highlight"] = serde_json::json!(false);
        stored["word_highlight_style"] = serde_json::json!("glow");
        stored["word_highlight_color"] = serde_json::json!("pink");
        let (settings, repaired) = parse_settings(&stored);
        assert!(repaired);
        assert_eq!(settings.word_highlight_style, WordHighlightStyle::Underline);
        assert_eq!(settings.word_highlight_color, WordHighlightColor::Pink);
        assert!(!settings.word_highlight);
        assert_eq!(settings.tts_speed, 1.5);

        // A free color, as a file edited by hand might carry.
        stored["word_highlight_style"] = serde_json::json!("marker");
        stored["word_highlight_color"] = serde_json::json!("#ff00ff");
        let (settings, repaired) = parse_settings(&stored);
        assert!(repaired);
        assert_eq!(settings.word_highlight_style, WordHighlightStyle::Marker);
        assert_eq!(settings.word_highlight_color, WordHighlightColor::Yellow);
        assert!(!settings.word_highlight);
        assert_eq!(settings.tts_speed, 1.5);
    }

    #[test]
    fn the_highlight_look_command_values_are_checked() {
        assert_eq!(
            WordHighlightStyle::from_setting_value("marker").unwrap(),
            WordHighlightStyle::Marker
        );
        assert!(WordHighlightStyle::from_setting_value("Marker").is_err());
        assert!(WordHighlightStyle::from_setting_value("").is_err());
        for (color, wire) in HIGHLIGHT_COLORS {
            assert_eq!(WordHighlightColor::from_setting_value(wire).unwrap(), color);
        }
        assert!(WordHighlightColor::from_setting_value("red").is_err());
        assert!(WordHighlightColor::from_setting_value("#409cff").is_err());
    }

    #[test]
    fn missing_or_corrupt_required_fields_keep_the_others() {
        let mut stored = stored_defaults();
        stored.as_object_mut().unwrap().remove("bindings");
        stored["audio_feedback"] = serde_json::json!("loud");
        stored["tts_speed"] = serde_json::json!(1.5);
        let (settings, repaired) = parse_settings(&stored);
        assert!(repaired);
        assert_eq!(settings.tts_speed, 1.5);
        assert!(!settings.audio_feedback);
        let (settings, repaired) = parse_settings(&serde_json::json!("garbage"));
        assert!(repaired);
        assert!(settings.bindings.contains_key("speak"));
    }

    #[test]
    fn a_corrupt_field_keeps_a_value_stored_under_its_old_name() {
        let stored = serde_json::json!({
            "bindings": {},
            "audio_feedback": true,
            "pt_br_normalizer_enabled": false,
            "tts_speed": "fast",
        });
        let (settings, repaired) = parse_settings(&stored);
        assert!(repaired);
        assert!(settings.audio_feedback);
        assert!(!settings.text_normalizer_enabled);
        assert_eq!(settings.tts_speed, default_tts_speed());
    }

    #[test]
    fn unknown_fields_and_bindings_survive_load_and_save() {
        let mut stored = stored_defaults();
        stored["setting_from_a_newer_version"] = serde_json::json!({"a": [1, 2]});
        stored["bindings"]["action_from_a_newer_version"] = serde_json::json!({
            "id": "action_from_a_newer_version",
            "name": "Newer",
            "description": "",
            "default_binding": "alt+r",
            "current_binding": "alt+r"
        });
        let (mut settings, repaired) = parse_settings(&stored);
        assert!(!repaired);
        settings.tts_speed = 1.5;
        let saved = merge_into_stored(Some(stored), &settings);
        assert_eq!(
            saved["setting_from_a_newer_version"],
            serde_json::json!({"a": [1, 2]})
        );
        assert_eq!(
            saved["bindings"]["action_from_a_newer_version"]["id"],
            "action_from_a_newer_version"
        );
        assert_eq!(saved["tts_speed"], 1.5);
        assert!(saved["bindings"].get("speak").is_some());
        // And again on the next load and save.
        let (settings, _) = parse_settings(&saved);
        let saved = merge_into_stored(Some(saved), &settings);
        assert!(saved.get("setting_from_a_newer_version").is_some());
        assert!(saved["bindings"]
            .get("action_from_a_newer_version")
            .is_some());
    }

    #[test]
    fn an_invalid_binding_is_dropped_and_the_valid_ones_stay() {
        let mut stored = stored_defaults();
        stored["tts_speed"] = serde_json::json!(1.5);
        stored["bindings"]["speak"]["current_binding"] = serde_json::json!("ctrl+shift+s");
        stored["bindings"]["broken"] = serde_json::json!({ "id": "broken" });
        let (settings, repaired) = parse_settings(&stored);
        assert!(repaired);
        assert_eq!(settings.tts_speed, 1.5);
        assert_eq!(settings.bindings["speak"].current_binding, "ctrl+shift+s");
        assert!(settings.bindings.contains_key("play_pause"));
        assert!(!settings.bindings.contains_key("broken"));
        let saved = merge_into_stored(Some(stored), &settings);
        assert!(saved["bindings"].get("broken").is_none());
        assert!(!parse_settings(&saved).1);
    }

    #[test]
    fn valid_file_is_not_repaired_and_missing_default_binding_is_added() {
        let (mut settings, repaired) = parse_settings(&stored_defaults());
        assert!(!repaired);
        assert!(!add_missing_bindings(&mut settings));
        settings.bindings.remove("play_pause");
        assert!(add_missing_bindings(&mut settings));
        assert!(settings.bindings.contains_key("play_pause"));
    }

    #[test]
    fn migrations_still_run_and_their_legacy_names_are_not_saved_back() {
        let mut stored = stored_defaults();
        let mut old = stored["bindings"]["speak"].clone();
        old["id"] = serde_json::json!("transcribe");
        old["current_binding"] = serde_json::json!("ctrl+t");
        let bindings = stored["bindings"].as_object_mut().unwrap();
        bindings.remove("speak");
        bindings.insert("transcribe".into(), old);
        let fields = stored.as_object_mut().unwrap();
        fields.remove("primary_language");
        fields.remove("text_normalizer_enabled");
        fields.remove("history_retention_period");
        fields.insert("pt_br_normalizer_enabled".into(), serde_json::json!(false));
        fields.insert(
            "recording_retention_period".into(),
            serde_json::json!("never"),
        );
        fields.insert("selected_kokoro_voice".into(), serde_json::json!("pf_dora"));

        let (mut settings, _) = parse_settings(&stored);
        assert!(migrate_settings(&mut settings));
        assert_eq!(settings.bindings["speak"].id, "speak");
        assert_eq!(settings.bindings["speak"].current_binding, "ctrl+t");
        assert_eq!(settings.primary_language, Some(Lang::PtBr));
        assert!(!settings.text_normalizer_enabled);
        assert_eq!(
            settings.history_retention_period,
            HistoryRetentionPeriod::Never
        );

        // The user changes the shortcut: the old id must not come back.
        settings.bindings.get_mut("speak").unwrap().current_binding = "ctrl+r".into();
        let saved = merge_into_stored(Some(stored), &settings);
        assert!(saved["bindings"].get("transcribe").is_none());
        assert!(saved.get("pt_br_normalizer_enabled").is_none());
        assert!(saved.get("recording_retention_period").is_none());
        let (mut reloaded, repaired) = parse_settings(&saved);
        assert!(!repaired);
        assert!(!migrate_settings(&mut reloaded));
        assert_eq!(reloaded.bindings["speak"].current_binding, "ctrl+r");
        assert!(!reloaded.text_normalizer_enabled);
    }

    #[test]
    fn a_read_restores_a_default_binding_that_did_not_parse() {
        let mut stored = stored_defaults();
        stored["bindings"]["speak"] = serde_json::json!({ "id": "speak" });
        let (settings, dirty) = settings_from_stored(Some(&stored));
        assert_eq!(settings.bindings["speak"].id, "speak");
        assert!(dirty, "the restored binding must be persisted");
        let (_, dirty) = settings_from_stored(Some(&stored_defaults()));
        assert!(!dirty);
    }

    #[test]
    fn unknown_properties_inside_a_binding_and_llm_preprocess_survive_a_save() {
        let mut stored = stored_defaults();
        stored["bindings"]["speak"]["hold_to_read"] = serde_json::json!(true);
        stored["llm_preprocess"]["provider"] = serde_json::json!("newer");
        let (mut settings, _) = parse_settings(&stored);
        settings.bindings.get_mut("speak").unwrap().current_binding = "ctrl+r".into();
        settings.llm_preprocess.model = "m2".into();
        let saved = merge_into_stored(Some(stored), &settings);
        assert_eq!(saved["bindings"]["speak"]["hold_to_read"], true);
        assert_eq!(saved["bindings"]["speak"]["current_binding"], "ctrl+r");
        assert_eq!(saved["llm_preprocess"]["provider"], "newer");
        assert_eq!(saved["llm_preprocess"]["model"], "m2");
        assert!(!parse_settings(&saved).1);
    }

    #[test]
    fn a_plaintext_key_inside_llm_preprocess_is_never_saved_back() {
        let mut stored = stored_defaults();
        stored["llm_preprocess"]["api_key"] = serde_json::json!("sk-old");
        let (settings, _) = parse_settings(&stored);
        let saved = merge_into_stored(Some(stored), &settings);
        assert!(saved["llm_preprocess"].get("api_key").is_none());
    }

    #[test]
    fn a_corrupt_primary_language_keeps_the_other_language_preferences() {
        let mut stored = stored_defaults();
        stored["primary_language"] = serde_json::json!("xx-YY");
        stored["primary_voice"] = serde_json::json!("pf_dora");
        stored["secondary_language"] = serde_json::json!("en-US");
        stored["secondary_voice"] = serde_json::json!("am_michael");
        // A legacy voice the first-start migration would read instead.
        stored["selected_kokoro_voice"] = serde_json::json!("ef_dora");
        let (settings, dirty) = settings_from_stored(Some(&stored));
        assert!(dirty, "the recovered language must be persisted");
        assert_eq!(settings.primary_language, Some(Lang::PtBr));
        assert_eq!(settings.primary_voice.as_deref(), Some("pf_dora"));
        assert_eq!(settings.secondary_language, Some(Lang::EnUs));
        assert_eq!(settings.secondary_voice.as_deref(), Some("am_michael"));
    }

    #[test]
    fn a_recovered_primary_language_differs_from_the_kept_second_language() {
        let mut stored = stored_defaults();
        stored["primary_language"] = serde_json::json!("xx-YY");
        stored["primary_voice"] = Value::Null;
        stored["secondary_language"] = serde_json::json!("pt-BR");
        stored["secondary_voice"] = serde_json::json!("pf_dora");
        // The legacy choice would pick Portuguese again.
        stored["selected_kokoro_voice"] = serde_json::json!("pm_alex");
        stored["selected_language"] = serde_json::json!("pt-BR");
        let (settings, dirty) = settings_from_stored(Some(&stored));
        assert!(dirty);
        let primary = settings.primary_language.expect("a primary language");
        assert!(primary.detected_apart_from(Lang::PtBr), "{primary:?}");
        let choice = settings.read_languages();
        assert_eq!(choice.languages.secondary, Some(Lang::PtBr));
        assert_eq!(settings.secondary_voice.as_deref(), Some("pf_dora"));
    }

    #[test]
    fn the_primary_fallback_skips_candidates_equal_to_the_second_language() {
        // The legacy voice is Portuguese like the second language, so the
        // legacy language is next.
        assert_eq!(
            fallback_primary(Some("pf_dora"), Some("es"), Some("pt-BR"), Some(Lang::PtBr)),
            Lang::Es
        );
        // Both Englishes count as one language for detection.
        assert_eq!(
            fallback_primary(None, Some("en-GB"), Some("fr-FR"), Some(Lang::EnUs)),
            Lang::Fr
        );
        // Every candidate is the second language: pick one apart from it.
        assert_eq!(
            fallback_primary(None, None, Some("pt-BR"), Some(Lang::PtBr)),
            Lang::EnUs
        );
        assert_eq!(
            fallback_primary(None, None, Some("en-US"), Some(Lang::EnGb)),
            Lang::PtBr
        );
        // Without a second language, the first-start order is kept.
        assert_eq!(fallback_primary(None, None, Some("es-ES"), None), Lang::Es);
    }

    #[test]
    fn a_file_without_a_primary_language_still_runs_the_first_start_migration() {
        let mut stored = stored_defaults();
        stored["primary_language"] = Value::Null;
        stored["selected_kokoro_voice"] = serde_json::json!("pf_dora");
        let (settings, dirty) = settings_from_stored(Some(&stored));
        assert!(dirty);
        assert_eq!(settings.primary_language, Some(Lang::PtBr));
        assert_eq!(settings.secondary_language, Some(Lang::EnUs));
        assert_eq!(settings.secondary_voice.as_deref(), Some("af_heart"));
    }

    #[test]
    fn the_startup_repair_keeps_the_language_preferences_on_the_next_read() {
        let mut stored = stored_defaults();
        stored["primary_language"] = serde_json::json!("xx-YY");
        stored["primary_voice"] = serde_json::json!("pf_dora");
        stored["secondary_language"] = serde_json::json!("en-US");
        stored["secondary_voice"] = serde_json::json!("am_michael");
        stored["selected_kokoro_voice"] = serde_json::json!("ef_dora");
        let (settings, changed) = startup_settings(&stored);
        assert!(changed);
        let saved = merge_into_stored(Some(stored), &settings);
        let (settings, dirty) = settings_from_stored(Some(&saved));
        assert!(!dirty);
        assert_eq!(settings.primary_language, Some(Lang::PtBr));
        assert_eq!(settings.primary_voice.as_deref(), Some("pf_dora"));
        assert_eq!(settings.secondary_language, Some(Lang::EnUs));
        assert_eq!(settings.secondary_voice.as_deref(), Some("am_michael"));
    }
}
