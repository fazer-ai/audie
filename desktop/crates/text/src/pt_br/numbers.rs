//! Numbers in words, and the pass that reads the ones no other rule took.

use std::sync::LazyLock;

use regex::Regex;

use super::context::Context;
use super::nouns::FEMININE_NOUNS;
use super::rewrite::replace_checked;
use super::scan::{char_after, char_before, dotted_token, is_word_char, re};

const UNITS_M: [&str; 20] = [
    "zero",
    "um",
    "dois",
    "três",
    "quatro",
    "cinco",
    "seis",
    "sete",
    "oito",
    "nove",
    "dez",
    "onze",
    "doze",
    "treze",
    "catorze",
    "quinze",
    "dezesseis",
    "dezessete",
    "dezoito",
    "dezenove",
];
const TENS: [&str; 10] = [
    "",
    "",
    "vinte",
    "trinta",
    "quarenta",
    "cinquenta",
    "sessenta",
    "setenta",
    "oitenta",
    "noventa",
];
const HUNDREDS_M: [&str; 10] = [
    "",
    "cento",
    "duzentos",
    "trezentos",
    "quatrocentos",
    "quinhentos",
    "seiscentos",
    "setecentos",
    "oitocentos",
    "novecentos",
];

fn under_thousand(n: u64, fem: bool) -> String {
    debug_assert!(n < 1000);
    if n == 100 {
        return "cem".into();
    }
    let mut parts: Vec<String> = Vec::new();
    let h = n / 100;
    let rest = n % 100;
    if h > 0 {
        let word = HUNDREDS_M[h as usize];
        parts.push(if fem && h > 1 {
            word.replace("os", "as")
        } else {
            word.to_string()
        });
    }
    if rest > 0 {
        let tail = if rest < 20 {
            unit_word(rest, fem)
        } else {
            let t = TENS[(rest / 10) as usize];
            if rest.is_multiple_of(10) {
                t.to_string()
            } else {
                format!("{t} e {}", unit_word(rest % 10, fem))
            }
        };
        parts.push(tail);
    }
    parts.join(" e ")
}

fn unit_word(n: u64, fem: bool) -> String {
    match (n, fem) {
        (1, true) => "uma".into(),
        (2, true) => "duas".into(),
        _ => UNITS_M[n as usize].into(),
    }
}

/// Largest number [`cardinal`] writes out (999 trilhões and the rest).
/// Anything bigger is left as written.
pub(super) const MAX_CARDINAL: u128 = 999_999_999_999_999;

/// Cardinal number in words. `fem` agrees the units and hundreds below a
/// million ("duzentas e uma pessoas"); millions are masculine nouns.
pub(super) fn cardinal(n: u64, fem: bool) -> String {
    if n == 0 {
        return "zero".into();
    }
    const SCALES: [(&str, &str); 5] = [
        ("", ""),
        ("mil", "mil"),
        ("milhão", "milhões"),
        ("bilhão", "bilhões"),
        ("trilhão", "trilhões"),
    ];
    let mut groups = Vec::new();
    let mut rest = n;
    while rest > 0 {
        groups.push(rest % 1000);
        rest /= 1000;
    }
    if groups.len() > SCALES.len() {
        return digits(&n.to_string());
    }
    let mut words: Vec<(String, u64)> = Vec::new();
    for (i, &g) in groups.iter().enumerate().rev() {
        if g == 0 {
            continue;
        }
        let group_fem = fem && i < 2;
        let text = match i {
            0 => under_thousand(g, group_fem),
            1 if g == 1 => "mil".to_string(),
            1 => format!("{} mil", under_thousand(g, group_fem)),
            _ => {
                let (one, many) = SCALES[i];
                format!(
                    "{} {}",
                    under_thousand(g, false),
                    if g == 1 { one } else { many }
                )
            }
        };
        words.push((text, g));
    }
    let last = words.len() - 1;
    let mut out = String::new();
    for (i, (text, g)) in words.iter().enumerate() {
        if i > 0 {
            // "e" before the last group when it is below a hundred or a
            // round hundred: "mil e cem", "mil e vinte", "mil duzentos e um".
            if i == last && (*g < 100 || g % 100 == 0) {
                out.push_str(" e ");
            } else {
                out.push(' ');
            }
        }
        out.push_str(text);
    }
    out
}

/// Digit by digit: "007" is "zero zero sete".
pub(super) fn digits(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_digit())
        .filter_map(|c| UNITS_M.get(c.to_digit(10)? as usize).copied())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Digits after a decimal comma: leading zeros one by one, then the rest
/// as a number ("05" is "zero cinco", "62" is "sessenta e dois").
pub(super) fn fraction_words(frac: &str) -> String {
    let zeros = frac.chars().take_while(|&c| c == '0').count();
    let rest = frac.trim_start_matches('0');
    let mut parts: Vec<String> = std::iter::repeat_n("zero".to_string(), zeros).collect();
    if !rest.is_empty() {
        match rest.parse::<u64>() {
            Ok(n) if rest.len() <= 3 => parts.push(cardinal(n, false)),
            _ => parts.push(digits(rest)),
        }
    }
    parts.join(" ")
}

/// A number as written in pt-BR ("1.234,5", "2026", "007") in words.
/// `None` when it is too big to say as a number (it is then left as written).
pub(super) fn number_words(raw: &str, fem: bool) -> Option<String> {
    let (int_part, frac) = match raw.split_once(',') {
        Some((i, f)) => (i, Some(f)),
        None => (raw, None),
    };
    let grouped = int_part.contains('.');
    let int_digits: String = int_part.chars().filter(|c| c.is_ascii_digit()).collect();
    // A leading zero or ten digits that are not a round number: an id.
    let id_like = int_digits.len() > 1 && int_digits.starts_with('0')
        || int_digits.len() >= 10 && !int_digits.ends_with("000");
    let int_words = if !grouped && id_like {
        digits(&int_digits)
    } else {
        cardinal(fitting(&int_digits)?, fem && frac.is_none())
    };
    Some(match frac {
        Some(f) if !f.is_empty() => format!("{int_words} vírgula {}", fraction_words(f)),
        _ => int_words,
    })
}

/// The ASCII digits of `raw` as a number [`cardinal`] can write out.
pub(super) fn fitting(raw: &str) -> Option<u64> {
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    let n: u128 = digits.parse().ok()?;
    if n > MAX_CARDINAL {
        return None;
    }
    u64::try_from(n).ok()
}

/// A pt-BR number: "1.234.567,89", "2026", "3,5".
pub(super) const NUM: &str = r"\d{1,3}(?:\.\d{3})+(?:,\d+)?|\d+(?:,\d+)?";

fn next_word_is_feminine(ctx: &Context, text: &str, end: usize) -> bool {
    let word: String = text
        .get(end..)
        .unwrap_or("")
        .trim_start()
        .chars()
        .take_while(|c| c.is_alphanumeric())
        .collect();
    let original = ctx.unshield_word(&word);
    let next = original
        .split(|c: char| !c.is_alphanumeric())
        .next()
        .unwrap_or("");
    FEMININE_NOUNS.contains(&next)
}

pub(super) fn numbers(ctx: &mut Context, text: &str) -> String {
    static NUMBER: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"-?(?:{NUM})")));
    replace_checked(ctx, text, &NUMBER, |ctx, text, m| {
        let s = m.as_str();
        let (minus, raw) = match s.strip_prefix('-') {
            Some(r) => (true, r),
            None => (false, s),
        };
        let before = char_before(text, m.start());
        if before.is_some_and(is_word_char) {
            return None;
        }
        if char_after(text, m.end()).is_some_and(|c| is_word_char(c) || c == '@') {
            return None;
        }
        // Part of a dotted run of digits like a version ("2.3.1").
        let glued = |c: Option<char>, next: Option<char>| {
            c.is_some_and(|c| c == '.' || c == ',') && next.is_some_and(|n| n.is_numeric())
        };
        let before_that = text.get(..m.start())?.chars().rev().nth(1);
        // A sign stands between a separator and the digits ("31,-2"): not glued.
        // After a dot glued to a word ("www.00", "v.2") it is part of a token.
        let dotted = before == Some('.') && before_that.is_some_and(is_word_char)
            || dotted_token(text, m.end(), m.end());
        if (!s.starts_with('-') && (glued(before, before_that) || dotted))
            || glued(
                char_after(text, m.end()),
                text.get(m.end()..)?.chars().nth(1),
            )
        {
            return None;
        }
        // A minus sign only after a space or at the start: "a-1" is not "a menos um".
        let minus = minus && before.is_none_or(|c| c.is_whitespace() || c == '(');
        let Some(words) = number_words(raw, next_word_is_feminine(ctx, text, m.end())) else {
            return Some(ctx.protect(s));
        };
        if s.starts_with('-') && !minus {
            return Some(format!("-{words}"));
        }
        Some(if minus {
            format!("menos {words}")
        } else {
            words
        })
    })
}
