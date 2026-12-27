//! Editing the user's dictionary.

use std::fmt;

use serde::{Deserialize, Serialize};

use super::PronunciationRule;
use super::canonical::TermKey;
use audie_user_text::Redacted;

/// Why an edit of the dictionary was refused. The messages leave the term out,
/// since the caller has it and it is the user's text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RuleError {
    #[error("no pronunciation rule has this id")]
    NotFound,
    #[error("the term cannot be empty")]
    EmptyTerm,
    #[error("another rule already covers this term")]
    Duplicate,
}

/// Fields the user edits. The caller assigns the id.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct PronunciationRuleInput {
    pub term: String,
    pub replacement: String,
    pub case_sensitive: bool,
}

impl fmt::Debug for PronunciationRuleInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PronunciationRuleInput")
            .field("term", &Redacted(&self.term))
            .field("replacement", &Redacted(&self.replacement))
            .field("case_sensitive", &self.case_sensitive)
            .finish()
    }
}

/// Validate `input` and append it to `rules` under `id`.
pub fn add_rule(
    rules: &mut Vec<PronunciationRule>,
    id: String,
    input: PronunciationRuleInput,
) -> Result<PronunciationRule, RuleError> {
    let rule = validated_rule(rules, id, input, true)?;
    rules.push(rule.clone());
    Ok(rule)
}

/// Validate `input` and replace the rule with `id`, keeping its position.
pub fn update_rule(
    rules: &mut [PronunciationRule],
    id: &str,
    input: PronunciationRuleInput,
) -> Result<PronunciationRule, RuleError> {
    let index = rules
        .iter()
        .position(|rule| rule.id == id)
        .ok_or(RuleError::NotFound)?;
    let rule = validated_rule(rules, id.to_string(), input, rules[index].enabled)?;
    rules[index] = rule.clone();
    Ok(rule)
}

/// Turn the rule with `id` on or off, leaving its other fields alone.
pub fn set_rule_enabled(
    rules: &mut [PronunciationRule],
    id: &str,
    enabled: bool,
) -> Result<PronunciationRule, RuleError> {
    let rule = rules
        .iter_mut()
        .find(|rule| rule.id == id)
        .ok_or(RuleError::NotFound)?;
    rule.enabled = enabled;
    Ok(rule.clone())
}

/// Remove the rule with `id`.
pub fn remove_rule(rules: &mut Vec<PronunciationRule>, id: &str) -> Result<(), RuleError> {
    let before = rules.len();
    rules.retain(|rule| rule.id != id);
    if rules.len() == before {
        return Err(RuleError::NotFound);
    }
    Ok(())
}

/// Whether a rule other than `except_id` already covers `term`: the same
/// canonical term, or the same one ignoring case when either rule ignores
/// case. The settings screen asks this too, so both use the same keys.
pub fn is_duplicate(
    rules: &[PronunciationRule],
    term: &str,
    case_sensitive: bool,
    except_id: Option<&str>,
) -> bool {
    let exact = TermKey::new(term, true).units;
    if exact.is_empty() {
        return false;
    }
    let folded = TermKey::new(term, false).units;
    rules.iter().any(|other| {
        Some(other.id.as_str()) != except_id
            && (TermKey::new(&other.term, true).units == exact
                || ((!other.case_sensitive || !case_sensitive)
                    && TermKey::new(&other.term, false).units == folded))
    })
}

/// Build the rule `id` from `input`, rejecting a blank term or a term that
/// another rule (any rule but `id`) already covers.
fn validated_rule(
    rules: &[PronunciationRule],
    id: String,
    input: PronunciationRuleInput,
    enabled: bool,
) -> Result<PronunciationRule, RuleError> {
    let term = input.term.trim().to_string();
    if term.is_empty() {
        return Err(RuleError::EmptyTerm);
    }
    if is_duplicate(rules, &term, input.case_sensitive, Some(&id)) {
        return Err(RuleError::Duplicate);
    }
    Ok(PronunciationRule {
        id,
        term,
        replacement: input.replacement,
        case_sensitive: input.case_sensitive,
        enabled,
    })
}

/// Decode a stored dictionary, dropping entries that do not parse. Anything
/// that is not a list (null included) is an empty dictionary.
pub fn rules_from_json(value: serde_json::Value) -> Vec<PronunciationRule> {
    match value {
        serde_json::Value::Array(items) => items
            .into_iter()
            .filter_map(|item| serde_json::from_value(item).ok())
            .collect(),
        _ => Vec::new(),
    }
}
