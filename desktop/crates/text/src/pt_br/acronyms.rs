//! Acronyms, spelled with the pt-BR letter names unless they read as a word.

use std::sync::LazyLock;

use regex::Regex;

use super::context::Context;
use super::rewrite::replace_checked;
use super::scan::{char_after, char_before, dotted_token, is_word_char, re};

fn letter_name(c: char) -> &'static str {
    match c {
        'A' => "a",
        'B' => "bê",
        'C' => "cê",
        'D' => "dê",
        'E' => "é",
        'F' => "efe",
        'G' => "gê",
        'H' => "agá",
        'I' => "i",
        'J' => "jota",
        'K' => "cá",
        'L' => "ele",
        'M' => "eme",
        'N' => "ene",
        'O' => "ó",
        'P' => "pê",
        'Q' => "quê",
        'R' => "erre",
        'S' => "esse",
        'T' => "tê",
        'U' => "u",
        'V' => "vê",
        'W' => "dáblio",
        'X' => "xis",
        'Y' => "ípsilon",
        'Z' => "zê",
        _ => "",
    }
}

pub(super) fn spell(acronym: &str) -> String {
    acronym
        .chars()
        .map(letter_name)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Read as a word although the syllable check would spell them.
const SPOKEN_ACRONYMS: &[&str] = &["CEP", "PIB", "MEC", "ONG", "USP", "FIESP", "EU", "OI", "AI"];
/// Spelled although they would pass as a word.
const SPELLED_ACRONYMS: &[&str] = &["API", "CEO", "UTI", "UFU", "EUA", "IPO", "UPA", "OEA"];

/// Whether an uppercase word reads as a pt-BR word: every consonant cluster
/// is a valid onset ("BR", "TR") or a valid coda followed by one ("S" + "C").
fn pronounceable(word: &str) -> bool {
    const ONSETS: &[&str] = &[
        "BL", "BR", "CL", "CR", "DR", "FL", "FR", "GL", "GR", "PL", "PR", "TR", "VR", "CH", "LH",
        "NH",
    ];
    const CODAS: &[char] = &['S', 'R', 'L', 'M', 'N', 'Z', 'X'];
    let is_vowel = |c: char| "AEIOUY".contains(c);
    let chars: Vec<char> = word.chars().collect();
    if chars.len() < 3 || !chars.iter().any(|&c| is_vowel(c)) {
        return false;
    }
    let mut runs: Vec<(bool, String)> = Vec::new();
    for &c in &chars {
        let v = is_vowel(c);
        match runs.last_mut() {
            Some((last_v, run)) if *last_v == v => run.push(c),
            _ => runs.push((v, c.to_string())),
        }
    }
    let valid_onset = |s: &str| s.len() == 1 || ONSETS.contains(&s);
    for (i, (vowel, run)) in runs.iter().enumerate() {
        if *vowel {
            if run.len() > 3 {
                return false;
            }
            continue;
        }
        let first = i == 0;
        let last = i == runs.len() - 1;
        let ok = if first {
            valid_onset(run)
        } else if last {
            match run.len() {
                1 => run.chars().next().is_some_and(|c| CODAS.contains(&c)),
                2 => matches!(run.as_str(), "NS" | "RS"),
                _ => false,
            }
        } else {
            match run.len() {
                1 => true,
                2 => valid_onset(run) || run.chars().next().is_some_and(|c| CODAS.contains(&c)),
                3 => {
                    let mut it = run.chars();
                    it.next().is_some_and(|c| CODAS.contains(&c)) && valid_onset(it.as_str())
                }
                _ => false,
            }
        };
        if !ok {
            return false;
        }
    }
    true
}

pub(super) fn acronyms(ctx: &mut Context, text: &str) -> String {
    static ACRONYM: LazyLock<Regex> = LazyLock::new(|| re(r"\b[A-Z]{2,6}\b"));
    replace_checked(ctx, text, &ACRONYM, |_, text, m| {
        let word = m.as_str();
        // Part of an id or a mixed token ("1T26", "4K"), or a roman numeral
        // left without context ("XXI").
        if char_before(text, m.start()).is_some_and(is_word_char)
            || char_after(text, m.end()).is_some_and(is_word_char)
            || word.chars().all(|c| "IVX".contains(c))
            || dotted_token(text, m.start(), m.end())
        {
            return None;
        }
        if SPOKEN_ACRONYMS.contains(&word) {
            return None;
        }
        if SPELLED_ACRONYMS.contains(&word) || !pronounceable(word) {
            return Some(spell(word));
        }
        None
    })
}
