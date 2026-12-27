//! From the language a person chose to one the model takes.

/// The model's own code for `asked`: the same one, or the same language from another region
/// (`pt-BR` asks for `pt`). A model that lists no language gets it as it came.
pub(crate) fn model_language(asked: &str, offered: &[String]) -> Option<String> {
    if offered.is_empty() {
        return Some(asked.to_owned());
    }
    offered
        .iter()
        .find(|code| code.eq_ignore_ascii_case(asked))
        .or_else(|| {
            offered
                .iter()
                .find(|code| base(code).eq_ignore_ascii_case(base(asked)))
        })
        .cloned()
}

fn base(code: &str) -> &str {
    code.split(['-', '_']).next().unwrap_or(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(asked: &str, offered: &[&str]) -> Option<String> {
        let offered: Vec<String> = offered.iter().map(ToString::to_string).collect();
        model_language(asked, &offered)
    }

    #[test]
    fn a_region_the_model_does_not_know_falls_to_the_language() {
        assert_eq!(pick("pt-BR", &["en", "pt"]).as_deref(), Some("pt"));
        assert_eq!(pick("pt", &["en-US", "pt-BR"]).as_deref(), Some("pt-BR"));
    }

    #[test]
    fn the_exact_region_wins() {
        assert_eq!(pick("pt-br", &["pt-PT", "pt-BR"]).as_deref(), Some("pt-BR"));
    }

    #[test]
    fn another_language_is_not_taken() {
        assert_eq!(pick("ja", &["en", "pt"]), None);
        // Not the start of a code: Filipino is not Finnish.
        assert_eq!(pick("fil", &["fi"]), None);
    }

    #[test]
    fn a_model_that_lists_nothing_decides_for_itself() {
        assert_eq!(pick("pt-BR", &[]).as_deref(), Some("pt-BR"));
    }
}
