//! What a term matches, and what replaces it.

use super::*;

#[test]
fn replaces_a_whole_word() {
    let rules = [rule("GitHub", "Guít-râb")];
    assert_eq!(
        apply("Abra o GitHub agora", &rules),
        "Abra o Guít-râb agora"
    );
}

#[test]
fn replaces_every_occurrence() {
    let rules = [rule("GitHub", "Guít-râb")];
    assert_eq!(apply("GitHub e GitHub", &rules), "Guít-râb e Guít-râb");
}

#[test]
fn leaves_text_without_matches_untouched() {
    let rules = [rule("GitHub", "Guít-râb")];
    let text = "Nada para trocar aqui, só café.";
    assert_eq!(apply(text, &rules), text);
}

#[test]
fn empty_rule_list_is_identity() {
    assert_eq!(apply("GitHub", &[]), "GitHub");
}

#[test]
fn does_not_match_inside_a_longer_word() {
    let rules = [rule("Git", "guít")];
    assert_eq!(apply("GitHub e Gitlab", &rules), "GitHub e Gitlab");
    assert_eq!(apply("legit", &rules), "legit");
}

#[test]
fn accented_letters_count_as_word_characters() {
    // "pa" must not match inside "pão" or "Pará", and "cafe" must not
    // match the start of "caféína".
    let rules = [rule("pa", "XX"), rule("cafe", "YY")];
    assert_eq!(apply("pão Pará", &rules), "pão Pará");
    assert_eq!(apply("caféína", &rules), "caféína");
    assert_eq!(apply("àpa", &rules), "àpa");
    assert_eq!(apply("paé", &rules), "paé");
}

#[test]
fn decomposed_accents_count_as_word_characters() {
    // "cafe" followed by a combining acute accent is "café", not "cafe".
    let rules = [rule("cafe", "XX")];
    assert_eq!(apply("cafe\u{301} quente", &rules), "cafe\u{301} quente");
}

#[test]
fn matches_terms_with_accents() {
    let rules = [rule("ação", "a-ção")];
    assert_eq!(
        apply("Uma ação, duas ações.", &rules),
        "Uma a-ção, duas ações."
    );
}

#[test]
fn digits_and_underscore_are_word_characters() {
    let rules = [rule("v2", "versão dois")];
    assert_eq!(
        apply("v2 v20 xv2 v2_beta", &rules),
        "versão dois v20 xv2 v2_beta"
    );
}

#[test]
fn punctuation_attached_outside_the_term() {
    let rules = [rule("GitHub", "Guít-râb")];
    assert_eq!(
        apply(
            "GitHub, GitHub. (GitHub) \"GitHub\" GitHub! GitHub? GitHub:",
            &rules
        ),
        "Guít-râb, Guít-râb. (Guít-râb) \"Guít-râb\" Guít-râb! Guít-râb? Guít-râb:"
    );
    assert_eq!(apply("GitHub’s", &rules), "Guít-râb’s");
}

#[test]
fn matches_at_the_edges_of_the_text() {
    let rules = [rule("GitHub", "Guít-râb")];
    assert_eq!(apply("GitHub", &rules), "Guít-râb");
    assert_eq!(apply("GitHub\n", &rules), "Guít-râb\n");
}

#[test]
fn terms_with_internal_punctuation() {
    let rules = [
        rule("fazer.ai", "fazer ponto ai"),
        rule("Node.js", "nóud jei és"),
        rule("C++", "cê mais mais"),
        rule("R$", "reais"),
    ];
    assert_eq!(
        apply("A fazer.ai usa Node.js e C++, custa R$ 10.", &rules),
        "A fazer ponto ai usa nóud jei és e cê mais mais, custa reais 10."
    );
    assert_eq!(apply("Visite fazer.ai.", &rules), "Visite fazer ponto ai.");
}

#[test]
fn term_edge_that_is_punctuation_needs_no_boundary() {
    // "C++" ends in a symbol, so what follows does not need to be a
    // separator. "R$" starts with a letter, so what precedes does.
    let rules = [rule("C++", "cê mais mais"), rule("R$", "reais")];
    assert_eq!(apply("C++20", &rules), "cê mais mais20");
    assert_eq!(apply("BR$ R$5", &rules), "BR$ reais5");
}

#[test]
fn a_symbol_with_a_variation_selector_needs_no_boundary() {
    // U+FE0F (emoji presentation) is a mark, but the grapheme is still
    // a symbol: "☀️" right after a word matches like "☀" does.
    let rules = [rule("\u{2600}\u{FE0F}", "sol"), rule("\u{2601}", "nuvem")];
    assert_eq!(apply("Sol\u{2600}\u{FE0F} hoje", &rules), "Solsol hoje");
    assert_eq!(apply("\u{2600}\u{FE0F}Sol", &rules), "solSol");
    assert_eq!(apply("Céu\u{2601}\u{FE0F}", &rules), "Céu\u{2601}\u{FE0F}");
    // A letter with a combining accent is still a word character, and so
    // is a mark standing alone.
    let rules = [rule("pa", "XX")];
    assert_eq!(apply("pa\u{301}", &rules), "pa\u{301}");
    assert_eq!(apply("\u{301}pa", &rules), "\u{301}pa");
}

#[test]
fn a_prepended_mark_does_not_hide_the_word_character_after_it() {
    // U+0600 (Arabic number sign) is Prepend: it and the digit after it
    // are one grapheme, which is a digit, so "cat" is not a whole word.
    let rules = [rule("cat", "gato")];
    assert_eq!(apply("cat\u{600}1", &rules), "cat\u{600}1");
    assert_eq!(apply("1\u{600}cat", &rules), "1\u{600}cat");
    assert_eq!(apply("cat \u{600}1", &rules), "gato \u{600}1");
    // A grapheme of Prepend characters only is classified by them:
    // U+0D4E (Malayalam letter dot reph) at the end is a letter.
    assert_eq!(apply("cat\u{D4E}", &rules), "cat\u{D4E}");
    assert_eq!(apply("cat\u{600}", &rules), "gato\u{600}");
    // A Prepend letter keeps its grapheme a word even when punctuation
    // follows it in the same grapheme.
    assert_eq!(apply("cat\u{D4E}!", &rules), "cat\u{D4E}!");
    assert_eq!(apply("cat\u{600}!", &rules), "gato\u{600}!");
    // Before a symbol it does not make a word character either.
    let rules = [rule("\u{2600}\u{FE0F}", "sol")];
    assert_eq!(apply("Sol\u{2600}\u{FE0F}", &rules), "Solsol");
}

#[test]
fn term_keys_follow_the_canonical_form() {
    // (term, case-sensitive, key). The settings screen asks the backend
    // (`is_duplicate`), so this table is the only definition.
    let cases = [
        ("A B", true, "A B"),
        ("a \u{301}b", true, "a \u{301}b"),
        ("a  \u{301}b", true, "a  \u{301}b"),
        ("  Cafe\u{301}\t\tnoir ", false, "caf\u{e9} noir"),
        ("Don\u{2019}t", false, "don't"),
        ("\u{201c}Quoted\u{201d}", true, "\"Quoted\""),
        ("wait\u{2026}", true, "wait..."),
        ("A\u{feff}B", true, "A\u{feff}B"),
        ("\u{85} A\u{3000}", true, "A"),
        ("A\u{a0}\u{2003}B", false, "a b"),
        ("\u{3a3}\u{391}\u{3a3}", false, "\u{3c3}\u{3b1}\u{3c3}"),
        ("GitHub", false, "github"),
        ("GitHub", true, "GitHub"),
        ("\u{2600}\u{fe0f}", true, "\u{2600}\u{fe0f}"),
    ];
    for (term, case_sensitive, key) in cases {
        let got: String = TermKey::new(term, case_sensitive)
            .units
            .into_iter()
            .collect();
        assert_eq!(got, key, "{term:?}");
    }
}

#[test]
fn internal_punctuation_must_match_exactly() {
    let rules = [rule("fazer.ai", "fazer ponto ai")];
    assert_eq!(apply("fazer ai fazerXai", &rules), "fazer ai fazerXai");
    assert_eq!(apply("www.fazer.ai", &rules), "www.fazer ponto ai");
}

#[test]
fn case_insensitive_by_default() {
    let rules = [rule("github", "Guít-râb")];
    assert_eq!(
        apply("GITHUB github GitHub", &rules),
        "Guít-râb Guít-râb Guít-râb"
    );
}

#[test]
fn case_insensitive_handles_accented_capitals() {
    let rules = [rule("ação", "a-ção")];
    assert_eq!(apply("AÇÃO", &rules), "a-ção");
}

#[test]
fn case_sensitive_only_matches_exact_case() {
    let rules = [cs_rule("US", "ú ésse")];
    assert_eq!(apply("US e us e Us", &rules), "ú ésse e us e Us");
}

#[test]
fn disabled_rules_are_ignored() {
    let mut disabled = rule("GitHub", "Guít-râb");
    disabled.enabled = false;
    assert_eq!(apply("GitHub", &[disabled]), "GitHub");
}

#[test]
fn blank_terms_are_ignored() {
    let rules = [rule("", "X"), rule("   ", "Y")];
    assert_eq!(apply("a b", &rules), "a b");
}

#[test]
fn surrounding_whitespace_in_the_term_is_ignored() {
    let rules = [rule("  GitHub ", "Guít-râb")];
    assert_eq!(apply("o GitHub.", &rules), "o Guít-râb.");
}

#[test]
fn whitespace_inside_a_term_matches_any_whitespace_run() {
    let rules = [rule("Visual Studio", "vijual stúdio")];
    assert_eq!(apply("Visual  Studio", &rules), "vijual stúdio");
    assert_eq!(apply("Visual\nStudio", &rules), "vijual stúdio");
    assert_eq!(apply("VisualStudio", &rules), "VisualStudio");
}

#[test]
fn longer_term_wins_over_shorter_term_at_the_same_position() {
    let rules = [rule("Visual", "vijual"), rule("Visual Studio", "vê esse")];
    assert_eq!(apply("Visual Studio e Visual", &rules), "vê esse e vijual");
}

#[test]
fn longer_term_wins_regardless_of_rule_order() {
    let short_first = [rule("Node", "nóud"), rule("Node.js", "nóud jei és")];
    let long_first = [rule("Node.js", "nóud jei és"), rule("Node", "nóud")];
    let text = "Node.js e Node";
    let expected = "nóud jei és e nóud";
    assert_eq!(apply(text, &short_first), expected);
    assert_eq!(apply(text, &long_first), expected);
}

#[test]
fn longer_term_wins_over_an_overlap_that_starts_earlier() {
    // "A B" starts first, but "B C D" is longer and overlaps it.
    let rules = [rule("A B", "1"), rule("B C D", "2")];
    assert_eq!(apply("A B C D", &rules), "A 2");
}

#[test]
fn first_rule_wins_between_equal_length_overlaps() {
    let rules = [rule("A B", "1"), rule("B C", "2")];
    assert_eq!(apply("A B C", &rules), "1 C");
}

#[test]
fn replacement_is_not_reprocessed_by_another_rule() {
    let rules = [
        rule("fazer.ai", "fazer ponto ai"),
        rule("ai", "ei ai"),
        rule("ponto", "PONTO"),
    ];
    assert_eq!(apply("fazer.ai", &rules), "fazer ponto ai");
    assert_eq!(apply("ai", &rules), "ei ai");
}

#[test]
fn replacement_is_not_reprocessed_by_its_own_rule() {
    let rules = [rule("a", "a a")];
    assert_eq!(apply("a b a", &rules), "a a b a a");
}

#[test]
fn chained_rules_do_not_cascade() {
    let rules = [rule("um", "dois"), rule("dois", "três")];
    assert_eq!(apply("um dois", &rules), "dois três");
}

#[test]
fn empty_replacement_removes_the_term() {
    let rules = [rule("hmm", "")];
    assert_eq!(apply("ok hmm certo", &rules), "ok  certo");
}

#[test]
fn regex_metacharacters_in_the_term_are_literal() {
    let rules = [rule("a.b", "X"), rule("(x)", "Y"), rule("[z]*", "W")];
    assert_eq!(apply("acb a.b", &rules), "acb X");
    assert_eq!(apply("x (x)", &rules), "x Y");
    assert_eq!(apply("z [z]*", &rules), "z W");
}

#[test]
fn keeps_multibyte_text_around_matches_intact() {
    let rules = [rule("GitHub", "Guít-râb")];
    assert_eq!(apply("→ GitHub ✓ 日本", &rules), "→ Guít-râb ✓ 日本");
}

#[test]
fn straight_and_curly_apostrophes_match_each_other() {
    let straight = [rule("don't", "dont")];
    let curly = [rule("don’t", "dont")];
    assert_eq!(apply("I don’t know", &straight), "I dont know");
    assert_eq!(apply("I don't know", &curly), "I dont know");
    assert_eq!(apply("“GitHub”", &[rule("\"GitHub\"", "X")]), "X");
}

#[test]
fn composed_term_matches_decomposed_text() {
    let rules = [rule("café", "cafezinho")];
    assert_eq!(
        apply("um cafe\u{301} quente", &rules),
        "um cafezinho quente"
    );
    assert_eq!(apply("CAFE\u{301}", &rules), "cafezinho");
}

#[test]
fn decomposed_term_matches_composed_text() {
    let rules = [rule("cafe\u{301}", "cafezinho")];
    assert_eq!(apply("um café quente", &rules), "um cafezinho quente");
}

#[test]
fn text_around_a_decomposed_match_is_preserved() {
    let rules = [rule("GitHub", "Guít-râb")];
    let text = "cafe\u{301} no GitHub, pa\u{303}o";
    assert_eq!(apply(text, &rules), "cafe\u{301} no Guít-râb, pa\u{303}o");
}

#[test]
fn spacing_marks_are_part_of_the_word() {
    // U+093F (vowel sign I) is a spacing mark outside the Latin ranges.
    let rules = [rule("क", "ka")];
    assert_eq!(apply("कि", &rules), "कि");
    assert_eq!(apply("क कि", &rules), "ka कि");
}

#[test]
fn case_insensitive_matching_folds_greek_sigma() {
    let rules = [rule("ΟΣ", "x")];
    assert_eq!(apply("οσ ος", &rules), "x x");
}

#[test]
fn padded_whitespace_does_not_change_priority() {
    // "A    B" is the same three-character term as "A B", so the longer
    // "B C D" still wins.
    let rules = [rule("A    B", "1"), rule("B C D", "2")];
    assert_eq!(apply("A B C D", &rules), "A 2");
}

#[test]
fn long_near_match_inside_one_word_is_fast() {
    let term = format!("{}b", "a".repeat(10_000));
    let text = "a".repeat(100_000);
    let rules = [rule(&term, "x")];
    let started = std::time::Instant::now();
    assert_eq!(apply(&text, &rules), text);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(2),
        "took {:?}",
        started.elapsed()
    );
}

#[test]
fn long_near_match_across_many_words_is_fast() {
    // Every word starts a candidate, and each one matches almost the
    // whole term before failing on its last letter.
    let term = format!("{}z", "a ".repeat(50_000));
    let text = "a ".repeat(300_000);
    let rules = [rule(&term, "x")];
    let started = std::time::Instant::now();
    assert_eq!(apply(&text, &rules), text);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(2),
        "took {:?}",
        started.elapsed()
    );
    // Matches are still found, and the longest rule still wins.
    let text = format!("{term} a z");
    let rules = [rule("a z", "y"), rule(&term, "x")];
    assert_eq!(apply(&text, &rules), "x y");
}

#[test]
fn occurrences_finds_overlapping_matches() {
    let chars = |s: &str| s.chars().collect::<Vec<_>>();
    let at = |hay: &str, needle: &str| -> Vec<usize> {
        occurrences(&chars(hay), &chars(needle))
            .iter()
            .enumerate()
            .filter_map(|(i, f)| f.then_some(i))
            .collect()
    };
    assert_eq!(at("aaa", "aa"), [0, 1]);
    assert_eq!(at("abababc", "ababc"), [2]);
    assert_eq!(at("abc", "abcd"), Vec::<usize>::new());
    assert_eq!(at("xyz", "z"), [2]);
}
