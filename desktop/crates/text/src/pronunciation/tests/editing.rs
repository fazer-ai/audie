//! Editing the dictionary, and reading it back.

use super::*;

#[test]
fn duplicates_use_the_canonical_keys() {
    let rules = [cs_rule("a \u{301}b", "1")];
    // A space a combining mark attaches to is not collapsed.
    assert!(!is_duplicate(&rules, "a  \u{301}b", true, None));
    assert!(is_duplicate(&rules, "a \u{301}b", true, None));
    // The rule being edited does not count, a blank term never does.
    assert!(!is_duplicate(
        &rules,
        "a \u{301}b",
        true,
        Some("a \u{301}b")
    ));
    assert!(!is_duplicate(&rules, "  ", true, None));
    let rules = [rule("GitHub", "1")];
    assert!(is_duplicate(&rules, " github ", true, None));
    assert!(!is_duplicate(
        &[cs_rule("GitHub", "1")],
        "github",
        true,
        None
    ));
}

#[test]
fn add_rule_appends_with_the_given_id_and_trimmed_term() {
    let mut rules = vec![rule("Git", "guít")];
    let added = add_rule(&mut rules, "id-2".into(), input("  GitHub ", "Guít-râb")).unwrap();
    assert_eq!(added.id, "id-2");
    assert_eq!(added.term, "GitHub");
    assert_eq!(added.replacement, "Guít-râb");
    assert_eq!(rules.len(), 2);
    assert_eq!(rules[1], added);
}

#[test]
fn add_rule_rejects_a_blank_term() {
    let mut rules = vec![];
    assert_eq!(
        add_rule(&mut rules, "1".into(), input("   ", "x")),
        Err(RuleError::EmptyTerm)
    );
    assert!(rules.is_empty());
}

#[test]
fn add_rule_allows_an_empty_replacement() {
    let mut rules = vec![];
    assert!(add_rule(&mut rules, "1".into(), input("hmm", "")).is_ok());
}

#[test]
fn add_rule_rejects_a_duplicate_term() {
    let mut rules = vec![rule("GitHub", "Guít-râb")];
    assert_eq!(
        add_rule(&mut rules, "2".into(), input("GitHub", "x")),
        Err(RuleError::Duplicate)
    );
    assert!(add_rule(&mut rules, "3".into(), input("github", "x")).is_err());
    assert_eq!(rules.len(), 1);
}

#[test]
fn add_rule_allows_case_sensitive_variants() {
    let mut rules = vec![cs_rule("US", "ú ésse")];
    let mut variant = input("us", "nós");
    variant.case_sensitive = true;
    assert!(add_rule(&mut rules, "2".into(), variant).is_ok());
    // A case-insensitive "Us" would overlap both, so it is a duplicate.
    assert!(add_rule(&mut rules, "3".into(), input("Us", "x")).is_err());
}

#[test]
fn update_rule_replaces_fields_in_place() {
    let mut rules = vec![rule("A", "a"), rule("B", "b"), rule("C", "c")];
    let mut changed = input(" Bê ", "bê");
    changed.case_sensitive = true;
    let updated = update_rule(&mut rules, "B", changed).unwrap();
    assert_eq!(updated.id, "B");
    assert_eq!(updated.term, "Bê");
    assert!(updated.case_sensitive);
    assert_eq!(rules[1], updated);
    assert_eq!(rules[0].term, "A");
    assert_eq!(rules[2].term, "C");
}

#[test]
fn update_rule_can_keep_its_own_term() {
    let mut rules = vec![rule("GitHub", "Guít-râb")];
    assert!(update_rule(&mut rules, "GitHub", input("GitHub", "guit rab")).is_ok());
    assert_eq!(rules[0].replacement, "guit rab");
}

#[test]
fn update_rule_rejects_a_term_used_by_another_rule() {
    let mut rules = vec![rule("A", "a"), rule("B", "b")];
    assert!(update_rule(&mut rules, "B", input("a", "x")).is_err());
    assert_eq!(rules[1].term, "B");
}

#[test]
fn update_rule_rejects_unknown_id_and_blank_term() {
    let mut rules = vec![rule("A", "a")];
    assert_eq!(
        update_rule(&mut rules, "missing", input("X", "x")),
        Err(RuleError::NotFound)
    );
    assert!(update_rule(&mut rules, "A", input(" ", "x")).is_err());
    assert_eq!(rules[0].term, "A");
}

#[test]
fn remove_rule_drops_only_that_rule() {
    let mut rules = vec![rule("A", "a"), rule("B", "b")];
    remove_rule(&mut rules, "A").unwrap();
    assert_eq!(rules, vec![rule("B", "b")]);
    assert!(remove_rule(&mut rules, "A").is_err());
}

#[test]
fn update_rule_keeps_the_enabled_flag() {
    let mut off = rule("A", "a");
    off.enabled = false;
    let mut rules = vec![off];
    let updated = update_rule(&mut rules, "A", input("A", "á")).unwrap();
    assert!(!updated.enabled);
    assert!(!rules[0].enabled);
}

#[test]
fn set_rule_enabled_changes_only_the_flag() {
    let mut rules = vec![rule("A", "a"), rule("B", "b")];
    let updated = set_rule_enabled(&mut rules, "B", false).unwrap();
    assert!(!updated.enabled);
    assert_eq!(updated.term, "B");
    assert_eq!(updated.replacement, "b");
    assert!(rules[0].enabled);
    assert!(!rules[1].enabled);
    assert!(set_rule_enabled(&mut rules, "missing", true).is_err());
}

#[test]
fn rules_from_json_drops_invalid_entries_and_keeps_the_rest() {
    let stored: serde_json::Value = serde_json::from_str(
        r#"[
            {"id": "1", "term": "GitHub", "replacement": "Guít-râb"},
            {"id": "2", "term": "sem substituição"},
            null,
            "texto solto",
            {"id": "3", "term": "fazer.ai", "replacement": "fazer ponto ai",
             "case_sensitive": true, "enabled": false}
        ]"#,
    )
    .unwrap();
    let rules = rules_from_json(stored);
    assert_eq!(rules.len(), 2);
    assert_eq!(rules[0].term, "GitHub");
    assert!(rules[0].enabled);
    assert_eq!(rules[1].term, "fazer.ai");
    assert!(rules[1].case_sensitive);
    assert!(!rules[1].enabled);
}

#[test]
fn rules_from_json_treats_non_lists_as_empty() {
    assert!(rules_from_json(serde_json::Value::Null).is_empty());
    assert!(rules_from_json(serde_json::json!({"id": "1"})).is_empty());
    assert!(rules_from_json(serde_json::json!("x")).is_empty());
}

#[test]
fn duplicates_are_detected_on_canonical_terms() {
    let mut rules = vec![rule("A B", "1")];
    assert!(add_rule(&mut rules, "2".into(), input("A    B", "x")).is_err());
    let mut rules = vec![rule("ΟΣ", "1")];
    assert!(add_rule(&mut rules, "2".into(), input("οσ", "x")).is_err());
    let mut rules = vec![rule("café", "1")];
    assert!(add_rule(&mut rules, "2".into(), input("cafe\u{301}", "x")).is_err());
    let mut rules = vec![rule("don't", "1")];
    assert!(add_rule(&mut rules, "2".into(), input("don’t", "x")).is_err());
}

#[test]
fn rule_defaults_when_deserializing() {
    let parsed: PronunciationRule = serde_json::from_value(serde_json::json!({
        "id": "1",
        "term": "GitHub",
        "replacement": "Guít-râb",
    }))
    .unwrap();
    assert!(!parsed.case_sensitive);
    assert!(parsed.enabled);
}

#[test]
fn debug_does_not_print_the_rule() {
    let secret = PronunciationRule {
        id: "1".into(),
        ..rule("segredo", "xis")
    };
    let printed = format!("{secret:?} {:?}", input("segredo", "xis"));
    assert_eq!(printed.matches("<7 bytes>").count(), 2);
    assert!(!printed.contains("xis"));
}
