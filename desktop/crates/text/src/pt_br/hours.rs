//! Hours on the clock and durations.

use std::sync::LazyLock;

use regex::Regex;

use super::context::Context;
use super::numbers::cardinal;
use super::rewrite::replace_caps;
use super::scan::{char_after, previous_word, re};

/// Words that put an hour on the clock: "às 14h30" is "às catorze e trinta",
/// a bare "1h20" is a duration.
pub(super) const CLOCK_WORDS: &[&str] = &[
    "às", "as", "das", "até", "pelas", "após", "desde", "antes", "depois",
];

/// An hour in words. On the clock it goes up to 24h (24h00 at most), a
/// duration can be longer ("25h30" of travel). Minutes stop at 59.
fn hour_words(h: u64, m: u64, clock: bool) -> Option<String> {
    let valid_clock = h < 24 || (h == 24 && m == 0);
    if m > 59 || (clock && !valid_clock) {
        return None;
    }
    let hours = cardinal(h, true);
    let hour_noun = if h == 1 { "hora" } else { "horas" };
    Some(match (clock, m) {
        (_, 0) => format!("{hours} {hour_noun}"),
        (true, m) => format!("{hours} e {}", cardinal(m, false)),
        (false, m) => format!(
            "{hours} {hour_noun} e {} {}",
            cardinal(m, false),
            if m == 1 { "minuto" } else { "minutos" }
        ),
    })
}

pub(super) fn hours(ctx: &mut Context, text: &str) -> String {
    static H: LazyLock<Regex> = LazyLock::new(|| re(r"\b(\d{1,2})h(\d{2})?\b"));
    static COLON: LazyLock<Regex> = LazyLock::new(|| re(r"\b(\d{1,2}):(\d{2})\b"));
    let text = replace_caps(ctx, text, &H, |ctx, text, c| {
        let start = c.get(0)?.start();
        let clock = CLOCK_WORDS.contains(&previous_word(ctx, text, start).as_str());
        let m = c.get(2).map_or(Some(0), |m| m.as_str().parse().ok())?;
        hour_words(c[1].parse().ok()?, m, clock)
    });
    replace_caps(ctx, &text, &COLON, |_, text, c| {
        let end = c.get(0)?.end();
        // "12:30:15" or "1:2" are not hours on the clock.
        if char_after(text, end).is_some_and(|ch| ch == ':' || ch.is_ascii_digit()) {
            return None;
        }
        hour_words(c[1].parse().ok()?, c[2].parse().ok()?, true)
    })
}
