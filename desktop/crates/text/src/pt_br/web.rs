//! Domains, e-mail addresses and URLs.

use std::sync::LazyLock;

use regex::Regex;

use super::acronyms::spell;
use super::context::Context;
use super::rewrite::{replace_caps, replace_checked};
use super::run_passes;
use super::scan::{char_after, is_word_char, re};

const WORD_TLDS: &[&str] = &[
    "com", "net", "org", "gov", "edu", "app", "dev", "info", "tech", "store", "online", "site",
    "blog", "xyz", "mil", "jus", "leg",
];
const TLDS: &str = "com|net|org|gov|edu|app|dev|info|tech|store|online|site|blog|xyz|ai|io|br|pt|us|uk|co|me|tv|es|fr|de|it|ar|mx|cl|jp|eu|ca|au|gg|so|ly|to|fm";

fn tld_words(label: &str) -> String {
    let lower = label.to_lowercase();
    if lower == "ai" {
        "êi ai".into()
    } else if lower == "io" {
        "i ó".into()
    } else if WORD_TLDS.contains(&lower.as_str()) {
        lower
    } else if lower.len() <= 2 {
        spell(&lower.to_uppercase())
    } else {
        lower
    }
}

/// "empresa.com.br" is "empresa ponto com ponto bê erre".
fn domain_words(ctx: &mut Context, domain: &str) -> String {
    let domain = domain.trim_end_matches('.');
    let domain = domain.strip_prefix("www.").unwrap_or(domain);
    let labels: Vec<&str> = domain.split('.').collect();
    let last = labels.len() - 1;
    labels
        .iter()
        .enumerate()
        .map(|(i, label)| {
            if i > 0 && (i == last || TLDS.split('|').any(|t| t.eq_ignore_ascii_case(label))) {
                tld_words(label)
            } else {
                // Each piece is read now, on its own ("123", "2kg", "4x5"),
                // so the domain comes out final and a second pass finds
                // nothing left to read in it.
                label
                    .split('-')
                    .map(|piece| run_passes(ctx, piece))
                    .collect::<Vec<_>>()
                    .join(" traço ")
            }
        })
        .collect::<Vec<_>>()
        .join(" ponto ")
}

/// A host name: labels of letters, digits and dashes, ending in a TLD of
/// letters ("www.exemplo.com.br"), and more than "www." alone.
fn valid_host(host: &str) -> bool {
    let host = host.trim_end_matches('.');
    let host = host.strip_prefix("www.").unwrap_or(host);
    let labels: Vec<&str> = host.split('.').collect();
    labels.len() >= 2
        && labels
            .iter()
            .all(|l| !l.is_empty() && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
        && labels
            .last()
            .is_some_and(|tld| tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic()))
}

pub(super) fn urls_and_emails(ctx: &mut Context, text: &str) -> String {
    static URL: LazyLock<Regex> =
        LazyLock::new(|| re(r#"(?i)\b(?:https?://|www\.)[^\s<>"'()\[\]]+"#));
    static EMAIL: LazyLock<Regex> = LazyLock::new(|| {
        re(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,}\b")
    });
    let text = replace_checked(ctx, text, &URL, |ctx, _, m| {
        let url = m.as_str();
        let trimmed = url.trim_end_matches(['.', ',', ';', ':', '!', '?']);
        let tail = &url[trimmed.len()..];
        let without_scheme = trimmed.split_once("://").map_or(trimmed, |(_, rest)| rest);
        let host = without_scheme
            .split(['/', '?', '#', ':'])
            .next()
            .unwrap_or(without_scheme);
        if !valid_host(host) {
            return None;
        }
        Some(format!("{}{tail}", domain_words(ctx, host)))
    });
    replace_checked(ctx, &text, &EMAIL, |ctx, _, m| {
        let (local, domain) = m.as_str().split_once('@')?;
        let local = local
            .replace('.', " ponto ")
            .replace('_', " underline ")
            .replace('-', " traço ");
        Some(format!("{local} arroba {}", domain_words(ctx, domain)))
    })
}

pub(super) fn domains(ctx: &mut Context, text: &str) -> String {
    static DOMAIN: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(
            r"\b([A-Za-z0-9][A-Za-z0-9-]*(?:\.[A-Za-z0-9][A-Za-z0-9-]*)*)\.({TLDS})\b"
        ))
    });
    replace_caps(ctx, text, &DOMAIN, |ctx, text, c| {
        let m = c.get(0)?;
        // "S.A" or a sentence glued to the next ("fim.Com") is not a domain.
        if c[2].chars().any(|ch| ch.is_uppercase())
            || c[1].chars().all(|ch| ch.is_uppercase() || ch == '.')
        {
            return None;
        }
        if char_after(text, m.end()).is_some_and(|ch| is_word_char(ch) || ch == '@') {
            return None;
        }
        Some(domain_words(ctx, m.as_str()))
    })
}
