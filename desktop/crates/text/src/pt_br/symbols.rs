//! Abbreviations and the symbols read as words.

use std::sync::LazyLock;

use regex::Regex;

use super::context::Context;
use super::rewrite::{replace_checked, replace_template};
use super::scan::{char_after, char_before, is_word_char, re};

pub(super) fn abbreviations(ctx: &mut Context, text: &str) -> String {
    static RULES: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
        vec![
            (re(r"\bTel\."), "Telefone"),
            (re(r"\btel\."), "telefone"),
            (re(r"\bAv\."), "Avenida"),
            (re(r"\bav\."), "avenida"),
            (re(r"\bPág\.\s?"), "Página "),
            (re(r"\bpág\.\s?"), "página "),
            (re(r"\bpp\.\s?(\d)"), "páginas $1"),
            (re(r"\bp\.\s?(\d)"), "página $1"),
            (re(r"\bCap\.\s?"), "Capítulo "),
            (re(r"\bcap\.\s?"), "capítulo "),
            (re(r"\b[Ss]éc\.\s?"), "século "),
            (re(r"\bDra\."), "doutora"),
            (re(r"\bDr\."), "doutor"),
            (re(r"\bSra\."), "senhora"),
            (re(r"\bSrta\."), "senhorita"),
            (re(r"\bSr\."), "senhor"),
            (re(r"\bProfa\."), "professora"),
            (re(r"\bProf\."), "professor"),
            (re(r"\bS\.A\.?"), "esse a"),
            (re(r"\bseg\. a sex\."), "segunda a sexta"),
            (re(r"\bseg\. a sáb\."), "segunda a sábado"),
        ]
    });
    let mut s = text.to_string();
    for (regex, replacement) in RULES.iter() {
        s = replace_template(ctx, &s, regex, replacement);
    }
    s
}

/// Whether a number starts at byte `at` and is not glued to a letter at
/// its end ("2", "20%", "1.500", but not "100das").
fn standalone_number_at(text: &str, at: usize) -> bool {
    let rest = text.get(at..).unwrap_or("");
    if !rest.starts_with(|c: char| c.is_ascii_digit()) {
        return false;
    }
    let after = rest.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == ',');
    !after.starts_with(|c: char| is_word_char(c))
}

pub(super) fn symbols(ctx: &mut Context, text: &str) -> String {
    static SYMBOL: LazyLock<Regex> = LazyLock::new(|| re(r"[&+=]"));
    static PER: LazyLock<Regex> =
        LazyLock::new(|| re(r"(\p{L})/(ano|mês|mes|dia|semana|hora|pessoa|unidade)\b"));
    // The neighbors are looked at, not consumed, so "+ +2" reads both signs.
    let s = replace_checked(ctx, text, &SYMBOL, |_, text, m| {
        let before = char_before(text, m.start());
        let after = char_after(text, m.end());
        let spaced_before = before.is_none_or(char::is_whitespace);
        let spaced_after = after.is_some_and(char::is_whitespace);
        match m.as_str() {
            "&" if spaced_before && spaced_after && before.is_some() => Some("e".into()),
            "=" if spaced_before && spaced_after && before.is_some() => Some("igual a".into()),
            "+" if spaced_before && spaced_after => Some("mais".into()),
            // "+20%", "+2": a sign before a number standing on its own.
            "+" if spaced_before && standalone_number_at(text, m.end()) => Some("mais ".into()),
            _ => None,
        }
    });
    replace_template(ctx, &s, &PER, "$1 por $2")
}
