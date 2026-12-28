use audie_contract::{Language, Settings};

/// The language of the person: the one chosen for the app, or the one of the system.
pub(crate) fn own_language(settings: &Settings) -> String {
    match settings.language {
        Language::Portuguese => "pt-BR".to_owned(),
        Language::English => "en-US".to_owned(),
        Language::System => sys_locale::get_locale().unwrap_or_else(|| "en-US".to_owned()),
    }
}

/// A page of the site, in Portuguese or in English.
pub(crate) fn site_page(language: &str, path: &str) -> String {
    if language.starts_with("pt") {
        format!("https://fazer.ai{path}")
    } else {
        format!("https://fazer.ai/en{path}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_of_the_site_is_in_the_language_of_the_app() {
        let page = |language| site_page(language, "/audie#lista");
        assert_eq!(page("pt-BR"), "https://fazer.ai/audie#lista");
        assert_eq!(page("en-US"), "https://fazer.ai/en/audie#lista");
    }
}
