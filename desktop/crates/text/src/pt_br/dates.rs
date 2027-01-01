//! Dates.

use std::sync::LazyLock;

use regex::Regex;

use super::context::Context;
use super::numbers::cardinal;
use super::rewrite::{Rewrite, replace_caps};
use super::scan::{is_word_char, re};

const MONTHS: [&str; 12] = [
    "janeiro",
    "fevereiro",
    "março",
    "abril",
    "maio",
    "junho",
    "julho",
    "agosto",
    "setembro",
    "outubro",
    "novembro",
    "dezembro",
];

/// Days in `month` of `year` (Gregorian, so 1900 is not a leap year).
fn days_in_month(month: u64, year: u64) -> u64 {
    match month {
        2 if (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400) => {
            29
        }
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// A date in words, `None` when the day does not exist in that month.
fn date_words(day: u64, month: u64, year: u64) -> Option<String> {
    let day = day_words(day, month, year)?;
    Some(format!("{day} de {}", cardinal(year, false)))
}

/// The day and the month of a date, which exist in `year`.
fn day_words(day: u64, month: u64, year: u64) -> Option<String> {
    if !(1..=12).contains(&month) || !(1..=days_in_month(month, year)).contains(&day) {
        return None;
    }
    let day_words = if day == 1 {
        "primeiro".to_string()
    } else {
        cardinal(day, false)
    };
    let month_name = MONTHS.get(usize::try_from(month - 1).ok()?)?;
    Some(format!("{day_words} de {month_name}"))
}

/// What counts, measures or numbers, even with a zero in front ("parcela 03/12").
const COUNTS: [&str; 44] = [
    "aula",
    "aulas",
    "ata",
    "capítulo",
    "capítulos",
    "documento",
    "edital",
    "episódio",
    "episódios",
    "etapa",
    "etapas",
    "exercício",
    "fase",
    "folha",
    "folhas",
    "item",
    "itens",
    "lote",
    "lotes",
    "mensalidade",
    "módulo",
    "módulos",
    "nota",
    "notas",
    "número",
    "pág",
    "página",
    "páginas",
    "parcela",
    "parcelas",
    "parte",
    "partes",
    "passo",
    "placar",
    "prestação",
    "prestações",
    "processo",
    "questão",
    "questões",
    "rodada",
    "slide",
    "slides",
    "tamanho",
    "versão",
];

/// The words of the date with no year at `start..end` of `text` ("10/05", "dia 1/5"), `None` for what may
/// as well be a fraction, a score or a proportion ("3/4", "nota 7/10", "50/30/20").
fn short_date_words(text: &str, start: usize, end: usize) -> Option<String> {
    // The one before in a list or in a period, which says what this one is.
    static JOINED: LazyLock<Regex> =
        LazyLock::new(|| re(r"\b(\d{1,2}/\d{1,2})(?:\s*,|\s+(?:e|ou|a|até))\s+$"));
    static UNTIL: LazyLock<Regex> = LazyLock::new(|| re(r"^\s+(?:a|até)\s+\d{1,2}/\d{2}\b"));
    let (before, after) = (text.get(..start)?, text.get(end..)?);
    let (day, month) = text.get(start..end)?.split_once('/')?;
    let is_apart = !before.ends_with(|c: char| is_word_char(c) || "/-.,_+=".contains(c));
    let mut ahead = after.chars();
    let goes_on = match ahead.next() {
        Some(c) if is_word_char(c) || "/%_".contains(c) => true,
        Some(c) if "-.,".contains(c) => ahead.next().is_some_and(is_word_char),
        _ => false,
    };
    if !is_apart || goes_on {
        return None;
    }
    // Any leap year: 29/02 is a day.
    let words = day_words(day.parse().ok()?, month.parse().ok()?, 2024)?;
    let word = before
        .split_whitespace()
        .next_back()
        .unwrap_or("")
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase();
    if ["dia", "dias", "data", "datas"].contains(&word.as_str()) {
        return Some(words);
    }
    let mut next = after.split_whitespace();
    let of_a_whole = match next.next() {
        // "10/05 das 9h às 18h"
        Some("das") => !next
            .next()
            .is_some_and(|word| word.starts_with(|c: char| c.is_ascii_digit())),
        Some(word) => ["do", "da", "dos"].contains(&word),
        None => false,
    };
    if of_a_whole || COUNTS.contains(&word.as_str()) {
        return None;
    }
    // "em 9/10 casos", but "em 09/10" and "em 25/12" are dates whatever follows.
    let is_part = day.parse::<u8>().ok()? <= month.parse::<u8>().ok()?;
    let is_counting =
        is_part && !day.starts_with('0') && !month.starts_with('0') && counts_what_follows(after);
    let first = JOINED.captures(before).and_then(|c| c.get(1));
    let is_date = match word.as_str() {
        "em" | "até" | "desde" if first.is_none() && month.len() == 2 => !is_counting,
        "de" if month.len() == 2 && UNTIL.is_match(after) => true,
        _ => {
            first.is_some_and(|first| short_date_words(text, first.start(), first.end()).is_some())
                || month.len() == 2 && (day.starts_with('0') || month.starts_with('0'))
        }
    };
    is_date.then_some(words)
}

/// Whether the text right after a fraction, or after the last one of a list, is a plural for it to
/// count ("9/10 casos"). It goes by the final "s", so a verb ("fomos") and the words that often come
/// after a date are left out.
fn counts_what_follows(after: &str) -> bool {
    static NEXT: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^((?:(?:\s*,|\s+(?:e|ou|a|até))\s+\d{1,2}/\d{1,2})*)\s+(\p{Ll}+s)\b")
    });
    static LISTED: LazyLock<Regex> = LazyLock::new(|| re(r"(\d{1,2})/(\d{1,2})"));
    const OTHERS: [&str; 53] = [
        "algumas", "alguns", "ambas", "ambos", "antes", "aos", "apenas", "após", "aquelas",
        "aqueles", "as", "através", "depois", "diversas", "diversos", "dois", "duas", "elas",
        "eles", "essas", "esses", "estas", "estes", "mais", "menos", "meus", "minhas", "muitas",
        "muitos", "nas", "nos", "nossas", "nossos", "nós", "os", "outras", "outros", "pelas",
        "pelos", "pois", "poucas", "poucos", "seis", "seus", "suas", "todas", "todos", "três",
        "umas", "uns", "várias", "vários", "às",
    ];
    const VERBS: [&str; 6] = ["amos", "emos", "imos", "ímos", "fomos", "somos"];
    let Some(found) = NEXT.captures(after) else {
        return false;
    };
    // There is no 25 out of 12, nor 2 written as 02, so "9/10 e 25/12" is a list of dates.
    let are_parts = LISTED.captures_iter(&found[1]).all(|listed| {
        let (part, whole) = (&listed[1], &listed[2]);
        let is_padded = part.starts_with('0') || whole.starts_with('0');
        !is_padded && part.parse::<u8>().ok() <= whole.parse::<u8>().ok()
    });
    let next = &found[2];
    are_parts && !OTHERS.contains(&next) && !VERBS.iter().any(|ending| next.ends_with(ending))
}

/// The month a written name or abbreviation stands for: the full name
/// (with or without the cedilla of "março") or its three-letter form.
fn month_number(word: &str) -> Option<u64> {
    const ABBREVIATIONS: [&str; 12] = [
        "jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez",
    ];
    let w = word.to_lowercase();
    let index = MONTHS
        .iter()
        .position(|m| *m == w)
        .or_else(|| (w == "marco").then_some(2))
        .or_else(|| ABBREVIATIONS.iter().position(|a| *a == w))?;
    u64::try_from(index + 1).ok()
}

/// "12 de ago. de 2026", "3 março 2026".
pub(super) const WRITTEN_DATE_PATTERN: &str =
    r"\b(\d{1,2})(?:\s+de)?\s+(\p{L}{3,9})(\.)?(?:\s+de)?\s+(\d{4})\b";

/// A date glued to an identifier ("pedido-2026-11-28", "lote 2026-11-28-b",
/// "relatorio_27/11/2026.pdf") is part of the identifier: the whole token
/// is kept as written, so no later rule reads its pieces.
fn dated_identifiers(ctx: &mut Context, text: &str) -> String {
    static DATE_SHAPE: LazyLock<Regex> =
        LazyLock::new(|| re(r"\d{1,2}/\d{1,2}/\d{4}|\d{4}-\d{2}-\d{2}"));
    let in_token = |c: char| is_word_char(c) || "-_/.".contains(c);
    // A letter, '_' or a mark right next to the date, or behind one joiner. A
    // digit there is another number ("2026-11-28-2026-12-01"), not a name.
    let glued = |next: Option<char>, beyond: Option<char>| match next {
        Some(c) if is_word_char(c) && !c.is_numeric() => true,
        Some(c) if "-/.".contains(c) => beyond.is_some_and(|b| is_word_char(b) && !b.is_numeric()),
        _ => false,
    };
    let mut rewrite = Rewrite::new(ctx, text);
    let mut last = 0;
    for m in DATE_SHAPE.find_iter(text) {
        if m.start() < last {
            continue;
        }
        let mut back = text[..m.start()].chars().rev();
        let mut ahead = text[m.end()..].chars();
        let before = glued(back.next(), back.next());
        let after = glued(ahead.next(), ahead.next());
        if !before && !after {
            continue;
        }
        let start = text[..m.start()]
            .char_indices()
            .rev()
            .take_while(|&(_, c)| in_token(c))
            .last()
            .map_or(m.start(), |(i, _)| i);
        let tail: usize = text[m.end()..]
            .chars()
            .take_while(|&c| in_token(c))
            .map(char::len_utf8)
            .sum();
        // A '.' that ends the sentence is not part of the token.
        let end = m.end() + text[m.end()..m.end() + tail].trim_end_matches('.').len();
        if start < last {
            continue;
        }
        rewrite.replace(start..end, &ctx.protect(&text[start..end]));
        last = end;
    }
    rewrite.finish(ctx)
}

pub(super) fn dates(ctx: &mut Context, text: &str) -> String {
    let text = dated_identifiers(ctx, text);
    let text = text.as_str();
    static NUMERIC: LazyLock<Regex> = LazyLock::new(|| re(r"\b(\d{1,2})/(\d{1,2})/(\d{4})\b"));
    static SHORT: LazyLock<Regex> = LazyLock::new(|| re(r"\b(\d{1,2})/(\d{1,2})\b"));
    static ISO: LazyLock<Regex> = LazyLock::new(|| re(r"\b(\d{4})-(\d{2})-(\d{2})\b"));
    static WRITTEN: LazyLock<Regex> = LazyLock::new(|| re(WRITTEN_DATE_PATTERN));
    // A day the month does not have ("31/02/2026") is not a date to read:
    // kept whole, so no later rule reads it as numbers.
    let text = replace_caps(ctx, text, &NUMERIC, |ctx, _, c| {
        date_words(c[1].parse().ok()?, c[2].parse().ok()?, c[3].parse().ok()?)
            .or_else(|| Some(ctx.protect(&c[0])))
    });
    let text = replace_caps(ctx, &text, &SHORT, |_, text, c| {
        let whole = c.get(0)?;
        short_date_words(text, whole.start(), whole.end())
    });
    let text = replace_caps(ctx, &text, &ISO, |ctx, _, c| {
        date_words(c[3].parse().ok()?, c[2].parse().ok()?, c[1].parse().ok()?)
            .or_else(|| Some(ctx.protect(&c[0])))
    });
    replace_caps(ctx, &text, &WRITTEN, |ctx, _, c| {
        let month = month_number(&c[2])?;
        // "set." is an abbreviation, "setembro." ends the sentence.
        if c.get(3).is_some() && c[2].chars().count() > 3 {
            return None;
        }
        date_words(c[1].parse().ok()?, month, c[4].parse().ok()?)
            .or_else(|| Some(ctx.protect(&c[0])))
    })
}
