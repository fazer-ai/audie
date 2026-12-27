mod editing;
mod matching;

use super::canonical::TermKey;
use super::matching::occurrences;
use super::*;

fn apply(text: &str, rules: &[PronunciationRule]) -> String {
    super::apply(text, rules).0
}

fn rule(term: &str, replacement: &str) -> PronunciationRule {
    PronunciationRule {
        id: term.to_string(),
        term: term.to_string(),
        replacement: replacement.to_string(),
        case_sensitive: false,
        enabled: true,
    }
}

fn cs_rule(term: &str, replacement: &str) -> PronunciationRule {
    PronunciationRule {
        case_sensitive: true,
        ..rule(term, replacement)
    }
}

fn input(term: &str, replacement: &str) -> PronunciationRuleInput {
    PronunciationRuleInput {
        term: term.to_string(),
        replacement: replacement.to_string(),
        case_sensitive: false,
    }
}
