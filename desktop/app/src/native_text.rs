//! The words the system draws and not the window: the tray, the menu at the top and the bar. They come from the same catalogs as the
//! window's, so there is one place to translate.

use audie_contract::{Language, Notice};
use audie_overlay::Names;
use serde_json::Value;

const ENGLISH: &str = include_str!("../../ui/locales/en.json");
const PORTUGUESE: &str = include_str!("../../ui/locales/pt-BR.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Text {
    CopyDictation,
    Open,
    Pause,
    Quit,
    Read,
    ReadScreen,
    Resume,
    Stop,
    Update,
}

impl Text {
    #[cfg(test)]
    const ALL: [Self; 9] = [
        Self::CopyDictation,
        Self::Open,
        Self::Pause,
        Self::Quit,
        Self::Read,
        Self::ReadScreen,
        Self::Resume,
        Self::Stop,
        Self::Update,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::CopyDictation => "copyDictation",
            Self::Open => "open",
            Self::Pause => "pause",
            Self::Quit => "quit",
            Self::Read => "read",
            Self::ReadScreen => "readScreen",
            Self::Resume => "resume",
            Self::Stop => "stop",
            Self::Update => "update",
        }
    }
}

/// The menu at the top of the screen, in the words macOS uses for them.
#[cfg(target_os = "macos")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MenuText {
    About,
    CloseWindow,
    Copy,
    Cut,
    Edit,
    File,
    FullScreen,
    Help,
    Hide,
    HideOthers,
    Minimize,
    Paste,
    Quit,
    Redo,
    SelectAll,
    Services,
    Undo,
    View,
    Window,
    Zoom,
}

#[cfg(target_os = "macos")]
impl MenuText {
    #[cfg(test)]
    const ALL: [Self; 20] = [
        Self::About,
        Self::CloseWindow,
        Self::Copy,
        Self::Cut,
        Self::Edit,
        Self::File,
        Self::FullScreen,
        Self::Help,
        Self::Hide,
        Self::HideOthers,
        Self::Minimize,
        Self::Paste,
        Self::Quit,
        Self::Redo,
        Self::SelectAll,
        Self::Services,
        Self::Undo,
        Self::View,
        Self::Window,
        Self::Zoom,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::About => "about",
            Self::CloseWindow => "closeWindow",
            Self::Copy => "copy",
            Self::Cut => "cut",
            Self::Edit => "edit",
            Self::File => "file",
            Self::FullScreen => "fullScreen",
            Self::Help => "help",
            Self::Hide => "hide",
            Self::HideOthers => "hideOthers",
            Self::Minimize => "minimize",
            Self::Paste => "paste",
            Self::Quit => "quit",
            Self::Redo => "redo",
            Self::SelectAll => "selectAll",
            Self::Services => "services",
            Self::Undo => "undo",
            Self::View => "view",
            Self::Window => "window",
            Self::Zoom => "zoom",
        }
    }
}

pub(crate) struct NativeText {
    catalog: Value,
}

impl NativeText {
    pub(crate) fn new(language: Language) -> Self {
        let catalog = if is_portuguese(language) {
            PORTUGUESE
        } else {
            ENGLISH
        };
        Self {
            catalog: serde_json::from_str(catalog).unwrap_or_default(),
        }
    }

    pub(crate) fn get(&self, text: Text) -> &str {
        self.at("tray", text.key())
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn menu(&self, text: MenuText) -> &str {
        self.at("menu", text.key())
    }

    /// The sentence for something that went wrong. The bar has room for one: the cause, when the
    /// person can do something about it.
    pub(crate) fn notice(&self, notice: &Notice) -> &str {
        let cause = notice.error.as_ref().and_then(|error| cause(&error.code));
        if let Some(key) = cause {
            return self.at("errors", key);
        }
        self.at("notices", &camel_case(&notice.code))
    }

    /// The kind of file the dialog shows.
    pub(crate) fn audio_and_video(&self) -> &str {
        self.at("files", "audioAndVideo")
    }

    /// The title of the dialog. The one of Ubuntu would be in English without it.
    pub(crate) fn choose_files(&self) -> &str {
        self.at("files", "choose")
    }

    pub(crate) fn bar(&self, key: &str) -> &str {
        self.at("bar", key)
    }

    /// What a screen reader calls the buttons of the bar: the words the app has for the same things
    /// elsewhere.
    pub(crate) fn bar_buttons(&self) -> Names {
        let text = |group, key| self.at(group, key).to_owned();
        Names {
            pause: text("tray", "pause"),
            resume: text("tray", "resume"),
            stop: text("tray", "stop"),
            finish: text("onboarding", "finish"),
            cancel: text("shortcut", "cancel"),
            open_text: text("general", "barText"),
            close_text: text("bar", "hideText"),
        }
    }

    /// A step of the permissions, with the name the app has in the settings.
    #[cfg(target_os = "macos")]
    pub(crate) fn guide(&self, line: audie_guide::Line, app: &str) -> String {
        self.at("guide", line.key()).replace("{{app}}", app)
    }

    /// What a shortcut does, on the screens of the system.
    #[cfg(target_os = "linux")]
    pub(crate) fn shortcut(&self, key: &str) -> &str {
        self.at("shortcutNames", key)
    }

    fn at(&self, group: &str, key: &str) -> &str {
        self.catalog["desktop"][group][key].as_str().unwrap_or("")
    }
}

/// In the catalogs, for the causes worth more than what failed. `ui/lib/errors.ts` has them all.
fn cause(code: &str) -> Option<&'static str> {
    Some(match code {
        "nothing_selected" => "noSelection",
        "model_missing" => "modelMissing",
        "unsupported_language" => "noVoice",
        "unknown_voice" => "unknownVoice",
        "protected_field" => "protectedField",
        "no_text_in_picture" => "noTextInPicture",
        "no_picture_language" => "noPictureLanguage",
        "screen_not_allowed" => "screenNotAllowed",
        "screen_refused" | "screen_refused_shared" => "screenRefused",
        "not_allowed" => "notAllowed",
        "no_audio_device" => "noDevice",
        "audio_device_busy" => "deviceBusy",
        "assistant_not_set_up" => "assistantNotSetUp",
        "assistant_unreachable" => "assistantUnreachable",
        "assistant_too_slow" => "assistantTooSlow",
        "assistant_bad_key" => "assistantBadKey",
        "assistant_no_credit" => "assistantNoCredit",
        "intel_on_apple" => "intelOnApple",
        "microphone_denied" | "microphone_not_asked" => "microphoneDenied",
        _ => return None,
    })
}

fn camel_case(code: &str) -> String {
    let mut words = code.split('_');
    let first = words.next().unwrap_or_default().to_owned();
    words.fold(first, |text, word| {
        let mut letters = word.chars();
        let initial = letters.next().map(|letter| letter.to_ascii_uppercase());
        text + &initial.into_iter().chain(letters).collect::<String>()
    })
}

/// Whether the app is in Portuguese. It is in English otherwise.
pub(crate) fn is_portuguese(language: Language) -> bool {
    match language {
        Language::Portuguese => true,
        Language::English => false,
        Language::System => sys_locale::get_locale()
            .is_some_and(|locale| locale.to_ascii_lowercase().starts_with("pt")),
    }
}

#[cfg(test)]
mod tests {
    use audie_contract::AppError;

    use super::*;

    #[test]
    fn the_bar_asks_for_the_right_version() {
        let notice = Notice {
            code: "dictation_off".to_owned(),
            error: Some(AppError::new("intel_on_apple")),
        };
        for language in [Language::English, Language::Portuguese] {
            assert!(NativeText::new(language).notice(&notice).contains("Apple"));
        }
    }

    #[test]
    fn every_button_of_the_bar_has_a_name_of_its_own() {
        for language in [Language::English, Language::Portuguese] {
            let names = NativeText::new(language).bar_buttons();
            let all = [
                names.pause,
                names.resume,
                names.stop,
                names.finish,
                names.cancel,
                names.open_text,
                names.close_text,
            ];
            assert!(all.iter().all(|name| !name.is_empty()), "{all:?}");
            let different: std::collections::HashSet<_> = all.iter().collect();
            assert_eq!(different.len(), all.len(), "{all:?}");
        }
    }

    #[test]
    fn every_text_is_in_both_catalogs() {
        for language in [Language::English, Language::Portuguese] {
            let texts = NativeText::new(language);
            for text in Text::ALL {
                let value = &texts.catalog["desktop"]["tray"][text.key()];
                assert!(
                    value.as_str().is_some_and(|value| !value.is_empty()),
                    "{text:?} in {language:?}"
                );
            }
            assert_ne!(texts.audio_and_video(), "", "{language:?}");
            assert_ne!(texts.choose_files(), "", "{language:?}");
            #[cfg(target_os = "macos")]
            for text in MenuText::ALL {
                assert_ne!(texts.menu(text), "", "{text:?} in {language:?}");
            }
            #[cfg(target_os = "macos")]
            for line in audie_guide::Line::ALL {
                assert_ne!(texts.guide(line, "audie"), "", "{line:?} in {language:?}");
            }
        }
    }
}
