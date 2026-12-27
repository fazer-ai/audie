//! The pieces of a text the rules read together.

use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use super::dates::WRITTEN_DATE_PATTERN;
use super::hours::CLOCK_WORDS;
use super::money::{AMOUNT_PATTERN, BARE_CURRENCY_PATTERN, OTHER_SCRIPT_AMOUNT_PATTERN};
use super::nouns::FEMININE_NOUNS;
use super::numbers::NUM;
use super::scan::{char_after, char_before, is_word_char, re};
use super::units::{dimension_pattern, unit_amount_pattern};
use super::versions::VERSION_PATTERN;

/// Byte spans of `text` the normalizer reads as one piece: an amount and
/// its currency, a number and its unit, a written date, the word that makes
/// an hour a clock time and the hour, a number and the noun it agrees with.
/// The chunker never cuts inside one, or each chunk would read half of it.
pub(super) fn protected_spans(text: &str) -> Vec<Range<usize>> {
    static SPANS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
        // Longest first: without `\b`, the first alternative that matches
        // wins, and "pessoa" must not stop short of "pessoas".
        let longest_first = |words: &[&str]| {
            let mut sorted = words.to_vec();
            sorted.sort_by_key(|w| std::cmp::Reverse(w.chars().count()));
            sorted.join("|")
        };
        let clock = longest_first(CLOCK_WORDS);
        let nouns = longest_first(FEMININE_NOUNS);
        [
            AMOUNT_PATTERN.to_string(),
            BARE_CURRENCY_PATTERN.to_string(),
            OTHER_SCRIPT_AMOUNT_PATTERN.to_string(),
            unit_amount_pattern(),
            dimension_pattern(),
            format!(r"({NUM})\s?%"),
            WRITTEN_DATE_PATTERN.to_string(),
            format!(r"(?i)(?:{clock})\s+\d{{1,2}}(?:h\d{{2}}|h|:\d{{2}})"),
            format!(r"(?i)(?:{NUM})\s+(?:{nouns})"),
            VERSION_PATTERN.to_string(),
        ]
        .iter()
        .map(|p| re(&without_word_boundaries(p)))
        .collect()
    });
    // Word boundaries are checked here, not with `\b` in the patterns: a
    // Unicode `\b` keeps the regex off its fast engines on text with
    // accents, and this runs on the whole selection before the first chunk.
    let mut spans: Vec<Range<usize>> = SPANS
        .iter()
        .flat_map(|regex| regex.find_iter(text).map(|m| m.range()))
        .filter(|&Range { start, end }| {
            !char_before(text, start).is_some_and(is_word_char)
                && !char_after(text, end).is_some_and(is_word_char)
        })
        .collect();
    spans.sort_by_key(|span| (span.start, span.end));
    spans
}

/// `pattern` without its `\b` assertions (see [`protected_spans`]).
fn without_word_boundaries(pattern: &str) -> String {
    pattern.replace(r"\b", "")
}
