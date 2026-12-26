//! From a model's raw transcript to text fit to paste.

mod case;
mod common;
mod fillers;
mod repeats;
mod words;

pub(crate) use case::capitalize_first;
pub(crate) use common::is_common_word;
pub use fillers::{Fillers, remove_fillers};
pub use repeats::collapse_repeats;
pub use words::{DEFAULT_TOLERANCE, apply_custom_words};

/// What [`clean`] does to a transcript.
///
/// No `Debug`: the custom words are often names of people and clients.
#[derive(Clone)]
pub struct Cleanup {
    /// Words and names written the way the person wants them.
    pub custom_words: Vec<String>,
    /// How different a word may be from a custom one. See [`apply_custom_words`].
    pub tolerance: f64,
    /// Which hesitations are removed.
    pub fillers: Fillers,
}

impl Default for Cleanup {
    fn default() -> Self {
        Self {
            custom_words: Vec::new(),
            tolerance: DEFAULT_TOLERANCE,
            fillers: Fillers::default(),
        }
    }
}

/// Runs the whole clean-up: custom words, fillers, repeats and spaces.
///
/// `language` is the code of the language the text is in, like `pt` or `pt-BR`, and `None` when
/// nobody knows. A guess is worse than `None`: it can delete real words of another language.
///
/// A result without a letter or digit is empty, since short clips of noise often come back as a
/// lone period.
#[must_use]
pub fn clean(raw: &str, language: Option<&str>, options: &Cleanup) -> String {
    let corrected = apply_custom_words(raw, &options.custom_words, options.tolerance);
    let without_fillers = remove_fillers(&corrected, language, &options.fillers);
    let text = collapse_repeats(&without_fillers);
    if text.chars().any(char::is_alphanumeric) {
        text
    } else {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_step_runs_in_order() {
        let options = Cleanup {
            custom_words: vec!["Noção".into(), "São Paulo".into()],
            ..Cleanup::default()
        };
        let raw = "  Uhm, a nocao fica  em em em sao paulo.  ";
        assert_eq!(
            clean(raw, Some("pt"), &options),
            "A Noção fica em São Paulo."
        );
    }

    #[test]
    fn noise_becomes_nothing() {
        for raw in ["", " . ", "?", "Hmm."] {
            assert_eq!(clean(raw, None, &Cleanup::default()), "");
        }
    }
}
