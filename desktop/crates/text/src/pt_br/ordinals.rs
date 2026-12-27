//! Ordinals ("3º produto").

use std::sync::LazyLock;

use regex::Regex;

use super::context::Context;
use super::rewrite::replace_caps;
use super::scan::{char_after, is_word_char, re};

pub(super) fn ordinal(n: u64, fem: bool) -> Option<String> {
    const ONES: [&str; 10] = [
        "", "primeiro", "segundo", "terceiro", "quarto", "quinto", "sexto", "sétimo", "oitavo",
        "nono",
    ];
    const TENS_O: [&str; 10] = [
        "",
        "décimo",
        "vigésimo",
        "trigésimo",
        "quadragésimo",
        "quinquagésimo",
        "sexagésimo",
        "septuagésimo",
        "octogésimo",
        "nonagésimo",
    ];
    const HUNDREDS_O: [&str; 10] = [
        "",
        "centésimo",
        "ducentésimo",
        "trecentésimo",
        "quadringentésimo",
        "quingentésimo",
        "sexcentésimo",
        "septingentésimo",
        "octingentésimo",
        "noningentésimo",
    ];
    if n == 0 || n > 1000 {
        return None;
    }
    let words: Vec<&str> = if n == 1000 {
        vec!["milésimo"]
    } else {
        [
            HUNDREDS_O[(n / 100) as usize],
            TENS_O[(n / 10 % 10) as usize],
            ONES[(n % 10) as usize],
        ]
        .into_iter()
        .filter(|w| !w.is_empty())
        .collect()
    };
    Some(
        words
            .iter()
            .map(|w| {
                if fem {
                    w.strip_suffix('o')
                        .map_or_else(|| w.to_string(), |stem| format!("{stem}a"))
                } else {
                    w.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join(" "),
    )
}

pub(super) fn ordinals(ctx: &mut Context, text: &str) -> String {
    static ORD: LazyLock<Regex> = LazyLock::new(|| re(r"\b(\d{1,4})\s?([ºª°])"));
    replace_caps(ctx, text, &ORD, |_, text, c| {
        let end = c.get(0)?.end();
        // 24°C and 24 °F are temperatures.
        let after = text.get(end..)?.trim_start();
        if c[2].eq("°") && (after.starts_with('C') || after.starts_with('F')) {
            return None;
        }
        if char_after(text, end).is_some_and(is_word_char) {
            return None;
        }
        ordinal(c[1].parse().ok()?, &c[2] == "ª")
    })
}
