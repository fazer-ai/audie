mod cases;
mod random;

use std::ops::Range;

use audie_timeline::OffsetMap;
use audie_timeline::align::map_spoken;

use super::context::Context;
use super::rewrite::{Stages, shared_words};
use super::symbols::abbreviations;
use super::{Pass, PtBr};
use crate::normalizer::Normalizer;
use cases::CASES;

fn normalize(text: &str) -> String {
    PtBr.normalize(text, &[])
}

/// `text` through some of the passes, with the map of what they did.
fn run_passes_mapped(text: &str, passes: &[Pass]) -> (String, Option<OffsetMap>) {
    let mut ctx = Context::unshielded();
    let mut stages = Stages::new(text, true);
    for pass in passes {
        stages.run(&mut ctx, pass);
    }
    stages.finish()
}

/// The chunker keeps an amount in digits of another script with its
/// symbol, or one chunk would read "US" as an acronym.
#[test]
fn foreign_digit_amounts_are_one_span() {
    let text = "Custa US$ -١٢ hoje";
    let start = text.find("US$").unwrap();
    let end = text.find(" hoje").unwrap();
    assert!(
        PtBr.protected_spans(text).contains(&(start..end)),
        "{:?}",
        PtBr.protected_spans(text)
    );
}

#[test]
fn spells_out_the_pt_br_cases() {
    let mut failures = Vec::new();
    for (input, expected) in CASES {
        let got = normalize(input);
        if got != *expected {
            failures.push(format!(
                "\n  in:   {input}\n  want: {expected}\n  got:  {got}"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} cases differ:{}",
        failures.len(),
        CASES.len(),
        failures.concat()
    );
}

/// Inputs that crashed the normalizer: Unicode digits glued to ASCII
/// ones, amounts too big for any integer.
#[test]
fn never_panics_on_reported_inputs() {
    // A number glued to digits of another script is not read at all.
    for input in [
        "1,١",
        "R$ 1,0١",
        "R$ 1,١",
        "3,٣%",
        "2ª١",
        "R$ 12.３４５",
        "R$ 12,３４",
        "US$ 1.５0",
        "12.３４５ pessoas",
    ] {
        assert_eq!(normalize(input), input, "from {input}");
    }
    for input in [
        "R$ 18446744073709551616",
        "R$ 18446744073709552 mil",
        "R$ 99999999999999999999999999999999999999999 mil",
        "1,00000000000000000000000000000000000000001",
        "99999999999999999999999 kg",
        "R$ 1,000000000000000000000000000000000000000001 mil",
    ] {
        let once = normalize(input);
        assert_eq!(normalize(&once), once, "from {input}");
    }
}

/// digits of other scripts, combining marks, emoji and huge numbers:
/// the normalizer never panics and a second pass changes nothing.
#[test]
fn random_text_never_panics_and_is_idempotent() {
    for seed in 1..=20000u64 {
        let text = random::text(seed);
        let once = normalize(&text);
        let twice = normalize(&once);
        assert!(
            twice == once,
            "seed {seed}\n  in:    {text:?}\n  once:  {once:?}\n  twice: {twice:?}"
        );
    }
}

/// The text an LLM already wrote out, and the normalizer's own output,
/// go through unchanged.
#[test]
fn normalizing_twice_changes_nothing() {
    for (input, _) in CASES {
        let once = normalize(input);
        assert_eq!(normalize(&once), once, "from {input}");
    }
}

/// `text` normalized with its map, which must describe the change.
fn mapped(text: &str, protected: &[Range<usize>]) -> (String, OffsetMap) {
    let (out, map) = PtBr.normalize_mapped(text, protected);
    assert_eq!(out, PtBr.normalize(text, protected), "{text:?}");
    let map = map.unwrap_or_else(|| panic!("no map for {text:?}"));
    assert!(map.verify(text, &out), "{text:?} -> {out:?}: {map:?}");
    (out, map)
}

/// Every pass records what it changes: the map of every case checks
/// out, and a word the normalizer did not touch maps back to itself.
#[test]
fn every_case_has_a_map_that_verifies() {
    for (input, expected) in CASES {
        let (out, map) = mapped(input, &[]);
        assert_eq!(&out, expected);
        for edit in map.edits() {
            assert_ne!(&input[edit.src.clone()], &out[edit.dst.clone()], "{input}");
        }
    }
}

#[test]
fn the_pt_corpus_has_maps_that_verify() {
    let corpus = include_str!("../../language/corpus/pt.txt");
    let mut changed = 0;
    for line in corpus.lines().filter(|l| !l.trim().is_empty()) {
        let (out, _) = mapped(line, &[]);
        changed += usize::from(out != line);
    }
    assert!(changed > 0, "the corpus has something to spell out");
}

#[test]
fn random_text_has_maps_that_verify() {
    for seed in 1..=5000u64 {
        let text = random::text(seed);
        mapped(&text, &[]);
    }
}

/// Shielded spans (dictionary terms) come back as written and the map
/// still checks out around them.
#[test]
fn shielded_spans_keep_a_map() {
    let text = "Às 14h30 o fazer.ai cobra R$ 10.";
    let at = text.find("fazer.ai").unwrap();
    let (out, map) = mapped(text, std::slice::from_ref(&(at..at + "fazer.ai".len())));
    assert!(out.contains("fazer.ai"));
    let back = map.map_back(out.find("fazer.ai").unwrap()..out.find(" cobra").unwrap());
    assert_eq!(&text[back], "fazer.ai");
}

/// A pass that changes the text without recording how leaves no map,
/// and the caller falls back to aligning the words.
#[test]
fn a_pass_without_recording_falls_back_to_the_alignment() {
    fn unrecorded(_: &mut Context, text: &str) -> String {
        text.replace("2026", "dois mil e vinte e seis")
    }
    let text = "O Dr. Silva chegou em 2026.";
    let (out, map) = run_passes_mapped(text, &[abbreviations, unrecorded]);
    assert_eq!(out, "O doutor Silva chegou em dois mil e vinte e seis.");
    assert!(map.is_none());
    let recorded = run_passes_mapped(text, &[abbreviations]).1;
    assert!(recorded.is_some());
    let map = map_spoken(text, &out, None);
    assert!(map.verify(text, &out));
    let at = out.find("vinte").unwrap();
    assert_eq!(&text[map.map_back(at..at + 5)], "2026");
    let at = out.find("Silva").unwrap();
    assert_eq!(&text[map.map_back(at..at + 5)], "Silva");
}

/// A template rule keeps the words it copies unchanged as their own:
/// "Consultas/dia" reads "Consultas por dia", and "Consultas" and "dia"
/// map back to themselves.
#[test]
fn template_rules_keep_copied_words_out_of_the_edit() {
    for (text, word) in [("Consultas/dia.", "Consultas"), ("Consultas/dia.", "dia")] {
        let (out, map) = mapped(text, &[]);
        let at = out.find(word).unwrap_or_else(|| panic!("{word} in {out}"));
        assert_eq!(&text[map.map_back(at..at + word.len())], word, "{text}");
    }
    // "p. 12" keeps its digit, for the number pass to read later.
    let text = "Veja a p. 12 agora.";
    let (out, map) = run_passes_mapped(text, &[abbreviations]);
    let (out, map) = (out, map.unwrap());
    let at = out.find("12").unwrap();
    assert_eq!(
        map.map_back(at..at + 2),
        text.find("12").unwrap()..text.find("12").unwrap() + 2
    );
    assert_eq!(shared_words("s/dia", "s por dia"), (1, 3));
    assert_eq!(shared_words("Pág. ", "Página "), (0, 1));
}

/// A candidate piece that the rules read as separate words keeps them
/// separate: "12 mais 2026" is not a date.
#[test]
fn a_candidate_span_read_apart_is_not_one_block() {
    let text = "12 mais 2026";
    let (out, map) = mapped(text, &[]);
    let at = out.find("mais").unwrap();
    assert_eq!(&text[map.map_back(at..at + 4)], "mais");
    let at = out.find("doze").unwrap();
    assert_eq!(&text[map.map_back(at..at + 4)], "12");
}
