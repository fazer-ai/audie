//! Finding a word the page gave in the selected text.

/// How many characters that are neither letters nor digits may sit between
/// two words of the page in the selected text (spaces, line breaks, a
/// bullet the page does not count as a word).
const MAX_GAP: usize = 16;

/// Whether `c` belongs to a script written without spaces between words
/// (Chinese, Japanese, Thai, Lao, Khmer, Myanmar), where the page puts word
/// boundaries between two letters.
pub(super) fn spaceless(c: char) -> bool {
    matches!(c as u32,
        0x0E00..=0x0EFF // Thai, Lao
        | 0x1000..=0x109F // Myanmar
        | 0x1780..=0x17FF // Khmer
        | 0x3040..=0x30FF // Hiragana, Katakana
        | 0x3400..=0x4DBF // CJK extension A
        | 0x4E00..=0x9FFF // CJK unified ideographs
        | 0xF900..=0xFAFF // CJK compatibility ideographs
        | 0xFF66..=0xFF9F // half-width Katakana
        | 0x20000..=0x3FFFF // CJK extensions B and later
    )
}

/// Where `word` starts in `raw`, at byte `from` or after a few characters
/// that are neither letters nor digits. A word ending in a letter or digit
/// must not be followed by one (the page's "a" is not the start of "abc"),
/// unless one of the two is from a script written without spaces.
pub(super) fn find_word(raw: &str, from: usize, word: &str) -> Option<usize> {
    let last = word.chars().last().filter(|c| c.is_alphanumeric());
    let mut at = from;
    for _ in 0..=MAX_GAP {
        let rest = raw.get(at..)?;
        if let Some(tail) = rest.strip_prefix(word) {
            let joined = match (last, tail.chars().next()) {
                (Some(l), Some(a)) => a.is_alphanumeric() && !spaceless(l) && !spaceless(a),
                _ => false,
            };
            if !joined {
                return Some(at);
            }
        }
        let c = rest.chars().next()?;
        if c.is_alphanumeric() {
            return None;
        }
        at += c.len_utf8();
    }
    None
}

/// Whether the page gave half a character for a word: Chromium splits a
/// character outside the Basic Multilingual Plane (an emoji) into its two
/// UTF-16 halves, and half of one reads as U+FFFD.
pub(super) fn is_half_character(word: &str) -> bool {
    !word.is_empty() && word.chars().all(|c| c == char::REPLACEMENT_CHARACTER)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_a_character_is_told_from_a_word() {
        assert!(is_half_character("\u{FFFD}"));
        assert!(!is_half_character(""));
        assert!(!is_half_character("a\u{FFFD}"));
    }

    #[test]
    fn find_word_skips_only_what_is_not_a_letter_or_digit() {
        assert_eq!(find_word("§1. Este", 0, "1"), Some(2));
        assert_eq!(find_word("  \n\nEste", 0, "Este"), Some(4));
        assert_eq!(find_word("abc Este", 0, "Este"), None);
        assert_eq!(find_word("abc", 0, "a"), None);
        assert_eq!(find_word("fazer.ai", 0, "fazer"), Some(0));
        // Words of a script written without spaces meet with no gap.
        assert_eq!(find_word("読み上げ", 0, "読み"), Some(0));
        assert_eq!(find_word("中文abc", 0, "中文"), Some(0));
        assert_eq!(find_word("ab中文", 0, "ab"), Some(0));
    }
}
