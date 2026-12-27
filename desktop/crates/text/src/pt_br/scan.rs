//! What the rules look at around a match.

use regex::Regex;
use unicode_normalization::char::is_combining_mark;

use super::context::Context;

/// Compiles a rule. `\d` means an ASCII digit: the rules parse what they
/// match as ASCII numbers, and Unicode `\d` would also match the digits of
/// other scripts ("١", "१"), which they cannot parse.
#[expect(
    clippy::expect_used,
    reason = "the patterns are constants of this module, and the tests compile them all"
)]
pub(super) fn re(pattern: &str) -> Regex {
    Regex::new(&pattern.replace(r"\d", "[0-9]")).expect("valid regex")
}

/// Text before byte `at`, for rules that look at the previous word.
pub(super) fn previous_word(ctx: &Context, text: &str, at: usize) -> String {
    let word = text
        .get(..at)
        .unwrap_or("")
        .trim_end()
        .rsplit(|c: char| !c.is_alphanumeric())
        .next()
        .unwrap_or("");
    let original = ctx.unshield_word(word);
    original
        .rsplit(|c: char| !c.is_alphanumeric())
        .next()
        .unwrap_or("")
        .to_string()
}

pub(super) fn char_before(text: &str, at: usize) -> Option<char> {
    text.get(..at)?.chars().next_back()
}

pub(super) fn char_after(text: &str, at: usize) -> Option<char> {
    text.get(at..)?.chars().next()
}

/// Whether `text[start..end]` is only part of a longer number: a '.' or
/// ',' joins it to a digit on either side ("1.2345m²", "3,5%" inside
/// "1.3,5%"). Such a match is left as written.
pub(super) fn glued_to_number(text: &str, start: usize, end: usize) -> bool {
    let joiner = |c: Option<char>| c.is_some_and(|c| c == '.' || c == ',');
    let before = text.get(..start).unwrap_or("");
    let after = text.get(end..).unwrap_or("");
    let mut back = before.chars().rev();
    let mut ahead = after.chars();
    (joiner(back.next()) && back.next().is_some_and(char::is_numeric))
        || (joiner(ahead.next()) && ahead.next().is_some_and(char::is_numeric))
}

/// A character that belongs to a word: a letter, a digit, '_', a joiner or
/// a combining mark ("SKU_123" and "e\u{301}12" are single tokens).
pub(super) fn is_word_char(c: char) -> bool {
    // Joiners count too, as in the regex `\w`.
    c.is_alphanumeric() || c == '_' || c == '\u{200c}' || c == '\u{200d}' || is_combining_mark(c)
}

/// Whether `text[start..end]` is one piece of a dotted token ("SKU.de",
/// "a.B.c"): a '.' joins it to a letter or digit on either side.
pub(super) fn dotted_token(text: &str, start: usize, end: usize) -> bool {
    let before = text.get(..start).unwrap_or("");
    let after = text.get(end..).unwrap_or("");
    let mut back = before.chars().rev();
    let mut ahead = after.chars();
    (back.next() == Some('.') && back.next().is_some_and(is_word_char))
        || (ahead.next() == Some('.') && ahead.next().is_some_and(is_word_char))
}
