//! Phone numbers, CPF, CNPJ, CEP and ranges of numbers.

use std::sync::LazyLock;

use regex::Regex;

use super::context::Context;
use super::numbers::{cardinal, digits};
use super::rewrite::{replace_caps, replace_checked};
use super::scan::{
    char_after, char_before, dotted_token, glued_to_number, is_word_char, previous_word, re,
};

/// Digits read in groups, as the pieces are written: "123.456.789-09" is
/// "um dois três, quatro cinco seis, sete oito nove, traço zero nove".
fn grouped_digits(id: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut pending_word: Option<&str> = None;
    let flush = |current: &mut String, parts: &mut Vec<String>, word: Option<&str>| {
        if current.is_empty() {
            return;
        }
        let spoken = digits(current);
        parts.push(match word {
            Some(w) => format!("{w} {spoken}"),
            None => spoken,
        });
        current.clear();
    };
    for c in id.chars() {
        match c {
            '0'..='9' => current.push(c),
            '-' => {
                flush(&mut current, &mut parts, pending_word.take());
                pending_word = Some("traço");
            }
            '/' => {
                flush(&mut current, &mut parts, pending_word.take());
                pending_word = Some("barra");
            }
            _ => flush(&mut current, &mut parts, pending_word.take()),
        }
    }
    flush(&mut current, &mut parts, pending_word.take());
    parts.join(", ")
}

pub(super) fn ids(ctx: &mut Context, text: &str) -> String {
    static PHONE: LazyLock<Regex> = LazyLock::new(|| re(r"\((\d{2})\)\s?(\d{4,5})-(\d{4})\b"));
    static CPF: LazyLock<Regex> = LazyLock::new(|| re(r"\b\d{3}\.\d{3}\.\d{3}-\d{2}\b"));
    static CNPJ: LazyLock<Regex> = LazyLock::new(|| re(r"\b\d{2}\.\d{3}\.\d{3}/\d{4}-\d{2}\b"));
    static CEP: LazyLock<Regex> = LazyLock::new(|| re(r"\b\d{5}-\d{3}\b|\b\d{2}\.\d{3}-\d{3}\b"));
    static MOBILE: LazyLock<Regex> = LazyLock::new(|| re(r"\b9\d{4}-\d{4}\b"));
    let text = replace_caps(ctx, text, &PHONE, |_, _, c| {
        Some(format!(
            "{}, {}, {}",
            cardinal(c[1].parse().ok()?, false),
            digits(&c[2]),
            digits(&c[3])
        ))
    });
    // A phone number is read like the prompt reads it: no "traço".
    let mut text = replace_checked(ctx, &text, &MOBILE, |_, text, m| {
        if char_before(text, m.start()).is_some_and(|ch| ch.is_ascii_digit() || ch == '.') {
            return None;
        }
        let (a, b) = m.as_str().split_once('-')?;
        Some(format!("{}, {}", digits(a), digits(b)))
    });
    for regex in [&*CNPJ, &*CPF, &*CEP] {
        text = replace_checked(ctx, &text, regex, |_, text, m| {
            if char_before(text, m.start()).is_some_and(|ch| ch.is_ascii_digit() || ch == '.') {
                return None;
            }
            Some(grouped_digits(m.as_str()))
        });
    }
    text
}

/// "10-20" is "dez a vinte", or "dez e vinte" after "entre".
pub(super) fn ranges(ctx: &mut Context, text: &str) -> String {
    static RANGE: LazyLock<Regex> = LazyLock::new(|| re(r"\b(\d{1,4})\s?-\s?(\d{1,4})\b"));
    replace_caps(ctx, text, &RANGE, |ctx, text, c| {
        let m = c.get(0)?;
        if char_before(text, m.start())
            .is_some_and(|ch| is_word_char(ch) || ch == '.' || ch == '/' || ch == '-')
        {
            return None;
        }
        if char_after(text, m.end()).is_some_and(|ch| is_word_char(ch) || ch == '-' || ch == '/') {
            return None;
        }
        if glued_to_number(text, m.start(), m.end()) || dotted_token(text, m.start(), m.end()) {
            return None;
        }
        let a: u64 = c[1].parse().ok()?;
        let b: u64 = c[2].parse().ok()?;
        if a >= b {
            return None;
        }
        let joiner = if previous_word(ctx, text, m.start()) == "entre" {
            "e"
        } else {
            "a"
        };
        Some(format!(
            "{} {joiner} {}",
            cardinal(a, false),
            cardinal(b, false)
        ))
    })
}
