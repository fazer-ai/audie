use audie_contract::{Language, Settings};

/// The language of the person: the one chosen for the app, or the one of the system.
pub(crate) fn own_language(settings: &Settings) -> String {
    match settings.language {
        Language::Portuguese => "pt-BR".to_owned(),
        Language::English => "en-US".to_owned(),
        Language::System => sys_locale::get_locale().unwrap_or_else(|| "en-US".to_owned()),
    }
}
