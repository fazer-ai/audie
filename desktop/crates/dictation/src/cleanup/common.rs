//! Everyday Portuguese words, which are never a misheard name.

use std::collections::HashSet;
use std::sync::LazyLock;

use unicode_normalization::UnicodeNormalization;

/// Written for this crate, lower case, with accents. Mostly the words a custom one can be mistaken
/// for: the most used, those told apart only by an accent, and those one letter from a name.
static PORTUGUESE: LazyLock<HashSet<&str>> =
    LazyLock::new(|| include_str!("words/pt.txt").split_whitespace().collect());

/// Whether `word`, without punctuation and in any case, is an everyday Portuguese word. Accents
/// count: "para" is one and "Pará" is not. Regular plurals are recognised by their singular.
pub(crate) fn is_common_word(word: &str) -> bool {
    let word: String = word.nfc().flat_map(char::to_lowercase).collect();
    [
        Some(word.as_str()),
        word.strip_suffix('s'),
        word.strip_suffix("es"),
    ]
    .into_iter()
    .flatten()
    .any(|form| PORTUGUESE.contains(form))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_and_plurals_are_seen_through_and_accents_are_not() {
        for word in [
            "para",
            "PARA",
            "Carros",
            "valores",
            "nação",
            "nac\u{327}a\u{303}o",
        ] {
            assert!(is_common_word(word), "{word}");
        }
        for word in ["pará", "nacao", "kanban", "", "s"] {
            assert!(!is_common_word(word), "{word}");
        }
    }

    #[test]
    fn the_list_is_lower_case_and_composed() {
        for word in PORTUGUESE.iter() {
            let normal: String = word.nfc().flat_map(char::to_lowercase).collect();
            assert_eq!(*word, normal);
        }
    }
}
