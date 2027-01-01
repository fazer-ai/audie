use serde::{Deserialize, Serialize};

/// The slowest and the fastest reading, as a percentage of 1x.
pub const MIN_SPEED: u16 = 50;
pub const MAX_SPEED: u16 = 300;
/// How fast a voice speaks at 1x, as a percentage of its own speed. Kokoro says 176 words a minute by
/// itself, in Portuguese and in English, and 1x is 250.
const VOICE_AT_NORMAL_SPEED: u16 = 142;

/// The speed that sounds as `percent` of the voice's own speed did, which is what the settings held
/// until 0.7. Who never chose one gets the new 1x.
#[must_use]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "in range, so the cast is exact"
)]
pub fn speed_from_voice(percent: f64) -> u16 {
    if (percent - 100.0).abs() < 0.5 {
        return 100;
    }
    let steps = (percent / f64::from(VOICE_AT_NORMAL_SPEED) * 20.0).round();
    (steps * 5.0).clamp(f64::from(MIN_SPEED), f64::from(MAX_SPEED)) as u16
}

/// How long the AI may take, in seconds.
pub const MIN_WAIT: u16 = 3;
pub const MAX_WAIT: u16 = 120;

/// The settings with the revision they were read at. A save sends the revision back, so a window
/// that was open while something else changed them cannot undo that change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct SettingsDocument {
    pub revision: u32,
    pub settings: Settings,
}

/// Every field has a default, so a file written by an older version still opens.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub language: Language,
    pub theme: Theme,
    pub launch_at_login: bool,
    pub check_for_updates: bool,
    pub bar: BarPlace,
    /// The bar has the text being read, when the words cannot be marked where they are. A button of
    /// the bar changes it too.
    pub bar_text: bool,
    pub reading: ReadingSettings,
    pub dictation: DictationSettings,
    pub assistant: AssistantSettings,
    pub history: HistorySettings,
    pub onboarding: Onboarding,
    pub pro_card: ProCard,
}

/// The card of the sidebar that tells about audie Pro. It waits for the second opening of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum ProCard {
    /// The window was not opened since the first steps.
    #[default]
    New,
    /// The next opening shows it.
    Due,
    /// Closed by the person, for good.
    Closed,
}

/// The steps that take the person from the first opening to using the app. Kept here because the
/// window closes on the way, when the settings of the system open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase", default)]
pub struct Onboarding {
    pub step: OnboardingStep,
    /// What the steps prepare.
    pub reading: bool,
    pub dictation: bool,
}

impl Default for Onboarding {
    fn default() -> Self {
        Self {
            step: OnboardingStep::default(),
            reading: true,
            dictation: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum OnboardingStep {
    #[default]
    Welcome,
    Downloads,
    Permissions,
    TryReading,
    TryDictation,
    Ready,
    /// The window opens on the settings.
    Finished,
}

/// Where the bar shows up over the other apps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum BarPlace {
    TopLeft,
    Top,
    TopRight,
    Left,
    Right,
    BottomLeft,
    /// The middle of the screen was a place too, over what the person reads.
    #[default]
    #[serde(alias = "center")]
    Bottom,
    BottomRight,
    Nowhere,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::default(),
            theme: Theme::default(),
            launch_at_login: false,
            check_for_updates: true,
            bar: BarPlace::default(),
            bar_text: false,
            reading: ReadingSettings::default(),
            dictation: DictationSettings::default(),
            assistant: AssistantSettings::default(),
            history: HistorySettings::default(),
            onboarding: Onboarding::default(),
            pro_card: ProCard::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum Language {
    #[default]
    #[serde(rename = "system")]
    System,
    #[serde(rename = "en")]
    English,
    #[serde(rename = "pt-BR")]
    Portuguese,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase", default)]
pub struct ReadingSettings {
    pub shortcut: String,
    pub pause_shortcut: Option<String>,
    /// Reads a part of the screen.
    pub screen_shortcut: Option<String>,
    /// The voice for each language, by the language without its region (`pt`). A language that is
    /// missing uses the app's own choice for it.
    pub voices: std::collections::BTreeMap<String, String>,
    /// As a percentage of 1x, which is about 250 words a minute: 150 is 1.5x.
    pub speed: u16,
    pub highlight: Highlight,
    /// The output device, by its system id. None follows the system.
    pub output_device: Option<String>,
    /// Numbers, dates and the like are said in full.
    pub spell_out: bool,
    pub rewrite: Rewrite,
    /// Words the voice should say another way.
    pub dictionary: Vec<Pronunciation>,
    pub keep_history: bool,
}

impl ReadingSettings {
    /// What to ask of a voice, as a percentage of its own speed.
    #[must_use]
    pub fn voice_speed(&self) -> u16 {
        // In range, `speed` is far from the limit of the number.
        (self.speed.min(MAX_SPEED) * VOICE_AT_NORMAL_SPEED + 50) / 100
    }
}

impl Default for ReadingSettings {
    fn default() -> Self {
        Self {
            shortcut: default_shortcut("option+shift+s", "ctrl+shift+s"),
            pause_shortcut: None,
            screen_shortcut: None,
            voices: std::collections::BTreeMap::new(),
            speed: 100,
            highlight: Highlight::default(),
            output_device: None,
            spell_out: true,
            rewrite: Rewrite::default(),
            dictionary: Vec::new(),
            keep_history: true,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Pronunciation {
    pub term: String,
    /// How it is said.
    pub replacement: String,
    /// Only when it is written with these capitals.
    #[serde(default)]
    pub case_sensitive: bool,
    /// Turned off, it stays on the list and changes nothing.
    #[serde(default = "yes")]
    pub enabled: bool,
}

fn yes() -> bool {
    true
}

/// The words are the person's, so they stay out of a debug print.
impl std::fmt::Debug for Pronunciation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Pronunciation(..)")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase", default)]
pub struct HistorySettings {
    /// Favorites stay whatever this says.
    pub keep: HistoryKeep,
    /// The sound too, of the readings and dictations that are kept.
    pub keep_audio: bool,
}

impl Default for HistorySettings {
    fn default() -> Self {
        Self {
            keep: HistoryKeep::default(),
            keep_audio: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum HistoryKeep {
    Week,
    #[default]
    Month,
    Year,
    Forever,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase", default)]
pub struct Highlight {
    pub enabled: bool,
    pub style: HighlightStyle,
    pub color: HighlightColor,
}

impl Default for Highlight {
    fn default() -> Self {
        Self {
            enabled: true,
            style: HighlightStyle::default(),
            color: HighlightColor::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum HighlightColor {
    #[default]
    Yellow,
    Green,
    Blue,
    Pink,
    Orange,
    Purple,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum HighlightStyle {
    /// Over the word, like a marker pen.
    #[default]
    Marker,
    Underline,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase", default)]
pub struct DictationSettings {
    pub shortcut: String,
    pub activation: Activation,
    /// The transcription model, by catalog id. None uses the app's own choice.
    pub model: Option<String>,
    /// The language spoken, by code. None lets the model tell.
    pub spoken_language: Option<String>,
    /// The microphone, by its system id. None follows the system.
    pub microphone: Option<String>,
    pub fillers: Fillers,
    /// Names and terms the transcript should spell this way.
    pub words: Vec<String>,
    pub tidy: Tidy,
    pub send: SendWith,
    pub sounds: Loudness,
    pub keep_history: bool,
}

impl Default for DictationSettings {
    fn default() -> Self {
        Self {
            shortcut: default_shortcut("option+space", "ctrl+space"),
            activation: Activation::default(),
            model: None,
            spoken_language: None,
            microphone: None,
            fillers: Fillers::default(),
            words: Vec::new(),
            tidy: Tidy::default(),
            send: SendWith::default(),
            sounds: Loudness::default(),
            keep_history: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum Activation {
    #[default]
    HoldOrToggle,
    PushToTalk,
    Toggle,
}

/// The hesitations that do not get into the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum Fillers {
    Keep,
    /// Sounds that are not words.
    #[default]
    Sounds,
    /// Also the words Portuguese speakers fill a pause with, such as "né" and "tipo".
    SoundsAndWords,
}

/// The AI goes over the text before it is typed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase", default)]
pub struct Tidy {
    /// In every dictation. Otherwise only in the ones made with `shortcut`.
    pub always: bool,
    /// Dictates and tidies. It is only taken from the system once a service is set up.
    pub shortcut: Option<String>,
    /// What to do, by the id of one of the app's prompts or of `prompts`.
    pub prompt: String,
    /// The ones the person wrote.
    pub prompts: Vec<Prompt>,
}

impl Default for Tidy {
    fn default() -> Self {
        Self {
            always: false,
            shortcut: Some(default_shortcut("option+shift+space", "ctrl+shift+space")),
            prompt: "clean".to_owned(),
            prompts: Vec::new(),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Prompt {
    pub id: String,
    pub name: String,
    pub instructions: String,
}

/// The words are the person's, so they stay out of a debug print.
impl std::fmt::Debug for Prompt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Prompt(..)")
    }
}

/// The key pressed after the text is typed, for the apps where it sends the message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum SendWith {
    #[default]
    Nothing,
    Enter,
    /// Command on macOS, Control on the others.
    ModifierEnter,
}

/// How loud the sounds of the app are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum Loudness {
    #[default]
    Off,
    Low,
    Medium,
    High,
}

/// The AI goes over the text before it is read.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase", default)]
pub struct Rewrite {
    pub enabled: bool,
    /// None is what the app asks for, which gets better with its versions.
    pub instructions: Option<String>,
}

/// The words are the person's, so they stay out of a debug print.
impl std::fmt::Debug for Rewrite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Rewrite({})", self.enabled)
    }
}

/// The language model that rewrites texts, where the person has one. The key is not here: it stays in
/// the keychain of the system.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase", default)]
pub struct AssistantSettings {
    /// A server that speaks OpenAI's API: `https://api.openai.com/v1`. Empty until it is set up.
    pub address: String,
    pub model: String,
    /// Another one of the same server for the readings. None is `model`.
    pub reading_model: Option<String>,
    pub effort: Effort,
    /// In seconds. After that the text goes on as it was.
    pub wait: u16,
}

impl Default for AssistantSettings {
    fn default() -> Self {
        Self {
            address: String::new(),
            model: String::new(),
            reading_model: None,
            effort: Effort::default(),
            wait: 15,
        }
    }
}

/// How long a model thinks before it answers, for the ones that do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum Effort {
    #[default]
    Automatic,
    None,
    Low,
    Medium,
    High,
}

fn default_shortcut(macos: &str, other: &str) -> String {
    if cfg!(target_os = "macos") {
        macos.to_owned()
    } else {
        other.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_from_an_older_version_opens_with_the_defaults_of_what_it_lacks() {
        let settings: Settings = serde_json::from_str(
            r#"{"reading":{"speed":250},"dictation":{"fillers":"keep"},"history":{"keep":"week"}}"#,
        )
        .unwrap_or_default();
        assert_eq!(settings.reading.speed, 250);
        assert!(settings.reading.highlight.enabled);
        assert!(!settings.bar_text);
        assert_eq!(settings.dictation.fillers, Fillers::Keep);
        assert_eq!(settings.dictation.tidy.prompt, "clean");
        assert_eq!(settings.history.keep, HistoryKeep::Week);
        assert!(settings.history.keep_audio);
        assert_eq!(
            settings.dictation.shortcut,
            DictationSettings::default().shortcut
        );
    }

    #[test]
    fn a_bar_in_the_middle_goes_to_the_bottom() {
        let settings: Result<Settings, _> = serde_json::from_str(r#"{"bar":"center"}"#);
        assert!(matches!(
            settings,
            Ok(Settings {
                bar: BarPlace::Bottom,
                ..
            })
        ));
    }

    #[test]
    fn a_new_install_starts_at_the_first_step() {
        let settings = Settings::default();
        assert_eq!(settings.onboarding.step, OnboardingStep::Welcome);
    }
}
