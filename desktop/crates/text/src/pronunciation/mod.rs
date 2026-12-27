//! Pronunciation dictionary: plain text substitutions applied right before
//! synthesis.
//!
//! None of the engines the reader drives (Kokoro locally, the OpenAI-compatible
//! remote engine) accepts a lexicon, so the dictionary rewrites the text
//! itself: the user writes a term and how it should sound.

mod canonical;
mod edit;
mod matching;
#[cfg(test)]
mod tests;

use std::fmt;

use serde::{Deserialize, Serialize};

pub use edit::{
    PronunciationRuleInput, RuleError, add_rule, is_duplicate, remove_rule, rules_from_json,
    set_rule_enabled, update_rule,
};
pub use matching::{apply, match_spans};

use audie_user_text::Redacted;

/// One entry of the user's dictionary.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct PronunciationRule {
    pub id: String,
    pub term: String,
    pub replacement: String,
    #[serde(default)]
    pub case_sensitive: bool,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

fn default_enabled() -> bool {
    true
}

impl fmt::Debug for PronunciationRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PronunciationRule")
            .field("id", &self.id)
            .field("term", &Redacted(&self.term))
            .field("replacement", &Redacted(&self.replacement))
            .field("case_sensitive", &self.case_sensitive)
            .field("enabled", &self.enabled)
            .finish()
    }
}
