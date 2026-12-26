//! Amounts of money, exact and computed in integers.

use std::sync::LazyLock;

use regex::Regex;

use super::context::Context;
use super::context::SHIELD_OPEN;
use super::numbers::{MAX_CARDINAL, cardinal, fitting, fraction_words, number_words};
use super::rewrite::{replace_caps, replace_checked};
use super::scan::{char_after, char_before, dotted_token, glued_to_number, is_word_char, re};

/// A signed amount with its currency and an optional scale ("R$ -1,5 mi").
/// Alternatives go longest first, so the chunker's copy without `\b`
/// (see `spans::protected_spans`) still takes the whole word.
pub(super) const AMOUNT_PATTERN: &str = r"(-\s?)?(R\$|US\$|U\$|€|\$)\s?(-\s?)?(\d[\d.,]*\d|\d)(?:\s?(milhões|milhoes|milhão|milhao|bilhões|bilhoes|bilhão|bilhao|trilhões|trilhão|mil|tri|bi|mi)\b)?";
/// A currency symbol without digits, as in a table header ("R$ mil").
pub(super) const BARE_CURRENCY_PATTERN: &str =
    r"(R\$|US\$|U\$|€)\s?(milhões|milhão|bilhões|bilhão|mil)?\b";

/// An amount in digits of another script: a separator only between digits,
/// so "R$ １２,R$ 5" leaves the comma and the next amount alone.
pub(super) const OTHER_SCRIPT_AMOUNT_PATTERN: &str =
    r"(?:R\$|US\$|U\$|€|\$)\s?[-+]?\s?[\p{N}&&[^0-9]](?:[.,]?\p{N})*";

pub(super) fn money(ctx: &mut Context, text: &str) -> String {
    static AMOUNT: LazyLock<Regex> = LazyLock::new(|| re(AMOUNT_PATTERN));
    static BARE: LazyLock<Regex> = LazyLock::new(|| re(BARE_CURRENCY_PATTERN));
    // An amount in digits of another script ("US$ １２", "R$ -١٢") is not
    // read, and its symbol stays with it: no later rule reads "US" apart.
    static OTHER_SCRIPT: LazyLock<Regex> = LazyLock::new(|| re(OTHER_SCRIPT_AMOUNT_PATTERN));
    let text = replace_checked(ctx, text, &OTHER_SCRIPT, |ctx, _, m| {
        Some(ctx.protect(m.as_str()))
    });
    let text = replace_caps(ctx, &text, &AMOUNT, |ctx, text, c| {
        let m = c.get(0)?;
        let symbol = c.get(2)?;
        let before = char_before(text, m.start());
        // Glued to the word before ("abc$5", "1000US$5"): not an amount, and
        // kept whole so no later rule reads it apart.
        if before.is_some_and(|ch| is_word_char(ch) || ch == '@')
            || char_before(text, symbol.start()).is_some_and(is_word_char)
            || dotted_token(text, m.start(), m.start())
        {
            return Some(ctx.protect(&c[0]));
        }
        let amount = c.get(4)?;
        let scale = c.get(5).map(|s| s.as_str());
        let end = c.get(5).map_or(amount.end(), |s| s.end());
        if scale.is_none() && char_after(text, end).is_some_and(|ch| is_word_char(ch) || ch == '@')
        {
            // "U$1000m²": not an amount, and no later rule reads it apart.
            return Some(ctx.protect(&c[0]));
        }
        // Digits of another script after a separator ("R$ 12.３４５"): the
        // amount is longer than what the ASCII pattern matched.
        if glued_to_number(text, amount.end(), amount.end()) {
            return Some(ctx.protect(&c[0]));
        }
        // A dictionary term right after the amount that would have been part
        // of it (its scale, more digits): reading the rest would change the
        // value, so the whole amount stays as written for the dictionary.
        if scale.is_none() && shielded_amount_part_after(ctx, text, end) {
            return Some(ctx.protect(&c[0]));
        }
        // "-R$ 10" and "R$ -10" are negative. A dash glued to a word ("a-R$ 5")
        // stays a dash.
        let leading = c.get(1).is_some();
        let minus = c.get(3).is_some()
            || leading && before.is_none_or(|ch| ch.is_whitespace() || ch == '(');
        let dash = if leading && !minus { "-" } else { "" };
        match money_words(&c[2], amount.as_str(), scale) {
            Some(words) => Some(format!(
                "{dash}{}{words}",
                if minus { "menos " } else { "" }
            )),
            // Not a valid amount, or too big to say: kept whole, so no later
            // rule reads the symbol and the digits apart.
            None => Some(ctx.protect(&c[0])),
        }
    });
    replace_caps(ctx, &text, &BARE, |ctx, text, c| {
        let m = c.get(0)?;
        if c.get(2).is_none() && shielded_amount_part_after(ctx, text, m.end()) {
            return Some(ctx.protect(&c[0]));
        }
        // Only a symbol standing alone: "U$€" or "R$abc" is not an amount.
        let glued = |ch: Option<char>| ch.is_some_and(|ch| is_word_char(ch) || "$€".contains(ch));
        if glued(char_before(text, m.start())) || glued(char_after(text, m.end())) {
            return None;
        }
        let (_, many) = currency(&c[1]);
        Some(match c.get(2).map(|m| m.as_str()) {
            Some("mil") => format!("mil {many}"),
            Some(scale) => format!("{scale} de {many}"),
            None => many.to_string(),
        })
    })
}

/// Whether the word at `at` (after one optional space) is a shielded
/// dictionary term that an amount would have taken in: a scale ("mil",
/// "milhões") or something starting with a digit.
fn shielded_amount_part_after(ctx: &Context, text: &str, at: usize) -> bool {
    let rest = text.get(at..).unwrap_or("");
    let rest = rest
        .strip_prefix(|c: char| c.is_whitespace())
        .unwrap_or(rest);
    let word: String = rest.chars().take_while(|c| c.is_alphanumeric()).collect();
    if !word.starts_with(SHIELD_OPEN) {
        return false;
    }
    let original = ctx.unshield_word(&word);
    if original == word.to_lowercase() {
        return false;
    }
    let first = original.split_whitespace().next().unwrap_or("");
    const SCALES: &[&str] = &[
        "mi",
        "milhão",
        "milhões",
        "milhao",
        "milhoes",
        "bi",
        "bilhão",
        "bilhões",
        "bilhao",
        "bilhoes",
        "tri",
        "trilhão",
        "trilhões",
        "mil",
    ];
    SCALES.contains(&first) || first.starts_with(|c: char| c.is_ascii_digit())
}

fn currency(symbol: &str) -> (&'static str, &'static str) {
    match symbol {
        "R$" => ("real", "reais"),
        "€" => ("euro", "euros"),
        _ => ("dólar", "dólares"),
    }
}

/// An amount split into its integer and decimal digits. pt-BR notation
/// ("1.234,56") for every currency. A dollar amount may also use the US
/// decimal point with exactly two decimals ("US$ 12.50", "US$ 1,234.56").
/// Anything else is not an amount.
fn parse_amount(symbol: &str, raw: &str) -> Option<(String, String)> {
    static PT_BR: LazyLock<Regex> =
        LazyLock::new(|| re(r"^(?:\d{1,3}(?:\.\d{3})+|\d+)(?:,(\d+))?$"));
    static US: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:\d{1,3}(?:,\d{3})+|\d+)\.(\d{2})$"));
    let dollar = matches!(symbol, "US$" | "U$" | "$");
    let (int_part, frac) = if let Some(c) = PT_BR.captures(raw) {
        let frac = c.get(1).map_or("", |f| f.as_str());
        (raw.split(',').next().unwrap_or(""), frac)
    } else {
        let c = US.captures(raw).filter(|_| dollar)?;
        (
            raw.split('.').next().unwrap_or(""),
            c.get(1).map_or("", |f| f.as_str()),
        )
    };
    let int: String = int_part.chars().filter(|c| c.is_ascii_digit()).collect();
    Some((int, frac.to_string()))
}

/// Exact value of `int,frac` times `factor`, as whole units and centavos.
/// `None` when it overflows or has a fraction of a centavo.
fn scaled_cents(int: &str, frac: &str, factor: u128) -> Option<(u128, u128)> {
    let places = u32::try_from(frac.len()).ok()?;
    let denominator = 10u128.checked_pow(places)?;
    let mantissa: u128 = format!("{int}{frac}").parse().ok()?;
    let value = mantissa.checked_mul(factor)?;
    let units = value / denominator;
    let rest = value % denominator;
    let cents_scaled = rest.checked_mul(100)?;
    if cents_scaled % denominator != 0 {
        return None;
    }
    Some((units, cents_scaled / denominator))
}

fn money_words(symbol: &str, amount: &str, scale: Option<&str>) -> Option<String> {
    let (_, many) = currency(symbol);
    let (int_raw, frac) = parse_amount(symbol, amount)?;
    let frac = frac.as_str();
    let pt_br_amount = if frac.is_empty() {
        int_raw.clone()
    } else {
        format!("{int_raw},{frac}")
    };
    if let Some(scale) = scale {
        let (scale_one, scale_many, factor) = match scale {
            "mil" => ("mil", "mil", 1_000u128),
            "mi" | "milhão" | "milhões" | "milhao" | "milhoes" => {
                ("milhão", "milhões", 1_000_000)
            }
            "bi" | "bilhão" | "bilhões" | "bilhao" | "bilhoes" => {
                ("bilhão", "bilhões", 1_000_000_000)
            }
            _ => ("trilhão", "trilhões", 1_000_000_000_000),
        };
        if factor == 1_000 {
            // "R$ 1,5 mil" is a plain amount: "mil e quinhentos reais".
            return match scaled_cents(&int_raw, frac, factor) {
                Some((units, cents)) => whole_amount(symbol, units, cents),
                None => Some(format!(
                    "{} mil {many}",
                    number_words(&pt_br_amount, false)?
                )),
            };
        }
        let int = fitting(&int_raw)?;
        // Below one unit of the scale the exact value is read: "R$ 0,5 milhão"
        // is "quinhentos mil reais", not "zero milhões e meio".
        if int == 0 && !frac.is_empty() {
            return match scaled_cents(&int_raw, frac, factor) {
                Some((units, cents)) => whole_amount(symbol, units, cents),
                None => Some(format!(
                    "{} {scale_one} de {many}",
                    number_words(&pt_br_amount, false)?
                )),
            };
        }
        let scale_word = if int == 1 { scale_one } else { scale_many };
        return Some(match frac {
            "" => format!("{} {scale_word} de {many}", cardinal(int, false)),
            "5" | "50" => format!("{} {scale_word} e meio de {many}", cardinal(int, false)),
            f => format!(
                "{} vírgula {} {scale_word} de {many}",
                cardinal(int, false),
                fraction_words(f)
            ),
        });
    }
    match scaled_cents(&int_raw, frac, 1) {
        Some((units, cents)) => whole_amount(symbol, units, cents),
        // A fraction of a centavo ("R$ 1,234") is read as written.
        None => Some(format!("{} {many}", number_words(&pt_br_amount, false)?)),
    }
}

/// `units` and `cents` of a currency in words: "dez reais e cinco centavos".
fn whole_amount(symbol: &str, units: u128, cents: u128) -> Option<String> {
    let (one, many) = currency(symbol);
    if units > MAX_CARDINAL || cents > 99 {
        return None;
    }
    let int = u64::try_from(units).ok()?;
    let cents = u64::try_from(cents).ok()?;
    let cents_words = |n: u64| {
        format!(
            "{} {}",
            cardinal(n, false),
            if n == 1 { "centavo" } else { "centavos" }
        )
    };
    if int == 0 {
        return Some(if cents == 0 {
            format!("zero {many}")
        } else if symbol == "R$" {
            cents_words(cents)
        } else {
            format!("{} de {one}", cents_words(cents))
        });
    }
    let unit = if int == 1 { one } else { many };
    // "um milhão de reais", but "um milhão e quinhentos mil reais".
    let of = if int >= 1_000_000 && int.is_multiple_of(1_000_000) {
        "de "
    } else {
        ""
    };
    let main = format!("{} {of}{unit}", cardinal(int, false));
    Some(if cents == 0 {
        main
    } else {
        format!("{main} e {}", cents_words(cents))
    })
}
