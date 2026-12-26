//! Percentages, units and dimensions.

use std::sync::LazyLock;

use regex::Regex;

use super::context::Context;
use super::numbers::{NUM, number_words};
use super::rewrite::replace_caps;
use super::scan::{char_after, char_before, dotted_token, glued_to_number, is_word_char, re};

pub(super) fn percent(ctx: &mut Context, text: &str) -> String {
    static PCT: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"({NUM})\s?%")));
    replace_caps(ctx, text, &PCT, |ctx, text, c| {
        let m = c.get(0)?;
        if char_before(text, m.start()).is_some_and(is_word_char)
            || glued_to_number(text, m.start(), c.get(1)?.end())
            || dotted_token(text, m.start(), m.start())
        {
            return None;
        }
        match number_words(&c[1], false) {
            Some(words) => Some(format!("{words} por cento")),
            None => Some(ctx.protect(&c[0])),
        }
    })
}

/// (symbol, singular, plural), longest symbols first.
const UNITS: &[(&str, &str, &str)] = &[
    ("km/h", "quilômetro por hora", "quilômetros por hora"),
    ("km²", "quilômetro quadrado", "quilômetros quadrados"),
    ("m²", "metro quadrado", "metros quadrados"),
    ("cm²", "centímetro quadrado", "centímetros quadrados"),
    ("m³", "metro cúbico", "metros cúbicos"),
    ("°C", "grau Celsius", "graus Celsius"),
    ("ºC", "grau Celsius", "graus Celsius"),
    ("°F", "grau Fahrenheit", "graus Fahrenheit"),
    ("km", "quilômetro", "quilômetros"),
    ("kg", "quilo", "quilos"),
    ("mg", "miligrama", "miligramas"),
    ("ml", "mililitro", "mililitros"),
    ("mL", "mililitro", "mililitros"),
    ("cm", "centímetro", "centímetros"),
    ("mm", "milímetro", "milímetros"),
    ("GB", "gigabaite", "gigabaites"),
    ("MB", "megabaite", "megabaites"),
    ("KB", "kilobaite", "kilobaites"),
    ("TB", "terabaite", "terabaites"),
    ("min", "minuto", "minutos"),
    ("g", "grama", "gramas"),
    ("m", "metro", "metros"),
    ("L", "litro", "litros"),
    ("l", "litro", "litros"),
];

fn unit_names(symbol: &str) -> Option<(&'static str, &'static str)> {
    let symbol = symbol.replace(' ', "");
    UNITS
        .iter()
        .find(|(s, _, _)| *s == symbol)
        .map(|(_, one, many)| (*one, *many))
}

/// A number and its unit ("12,5 km/h", "-3 °C").
pub(super) fn unit_amount_pattern() -> String {
    format!(r"(-?)({NUM})\s?({})", unit_pattern())
}

/// Two numbers and an optional unit ("4x5 m").
pub(super) fn dimension_pattern() -> String {
    format!(r"\b({NUM})\s?[x×]\s?({NUM})(?:\s?({}))?", unit_pattern())
}

fn unit_pattern() -> String {
    let alternatives: Vec<String> = UNITS
        .iter()
        .map(|(s, _, _)| regex::escape(s).replace("°", "°\\s?").replace("º", "º\\s?"))
        .collect();
    alternatives.join("|")
}

pub(super) fn units(ctx: &mut Context, text: &str) -> String {
    static UNIT: LazyLock<Regex> = LazyLock::new(|| re(&unit_amount_pattern()));
    replace_caps(ctx, text, &UNIT, |ctx, text, c| {
        let m = c.get(0)?;
        let before = char_before(text, m.start());
        if before.is_some_and(is_word_char)
            || glued_to_number(text, m.start(), c.get(2)?.end())
            || dotted_token(text, m.start(), m.start())
        {
            return None;
        }
        if char_after(text, m.end()).is_some_and(|ch| is_word_char(ch) || ch == '@') {
            return None;
        }
        let (one, many) = unit_names(&c[3])?;
        let raw = &c[2];
        let name = if raw == "1" { one } else { many };
        let minus = !c[1].is_empty() && before.is_none_or(|ch| ch.is_whitespace());
        let sign = if minus {
            "menos "
        } else if !c[1].is_empty() {
            "-"
        } else {
            ""
        };
        match number_words(raw, false) {
            Some(words) => Some(format!("{sign}{words} {name}")),
            None => Some(ctx.protect(&c[0])),
        }
    })
}

/// "4x5 m" is "quatro por cinco metros".
pub(super) fn dimensions(ctx: &mut Context, text: &str) -> String {
    static DIM: LazyLock<Regex> = LazyLock::new(|| re(&dimension_pattern()));
    replace_caps(ctx, text, &DIM, |ctx, text, c| {
        let m = c.get(0)?;
        if glued_to_number(text, m.start(), c.get(2)?.end())
            || dotted_token(text, m.start(), m.start())
        {
            return None;
        }
        // Glued to a word after it ("4x5°CXIV"): kept whole, so no later
        // rule reads the numbers apart from what follows.
        if char_after(text, m.end()).is_some_and(|ch| is_word_char(ch) || ch == '@') {
            return Some(ctx.protect(&c[0]));
        }
        let unit = match c.get(3) {
            Some(u) => format!(" {}", unit_names(u.as_str())?.1),
            None => String::new(),
        };
        match (number_words(&c[1], false), number_words(&c[2], false)) {
            (Some(a), Some(b)) => Some(format!("{a} por {b}{unit}")),
            _ => Some(ctx.protect(&c[0])),
        }
    })
}
