//! Converts text positions between the units each system counts in:
//! - UTF-8 bytes: Rust.
//! - UTF-16 code units: JavaScript, the macOS and Windows APIs, the hosted
//!   voice's word offsets.
//! - Unicode code points: AT-SPI on Linux.

/// One place in the text, in every unit.
#[derive(Debug, Clone, Copy, Default)]
struct Position {
    byte: usize,
    u16: usize,
    char: usize,
}

impl Position {
    fn after(self, ch: char) -> Self {
        Self {
            byte: self.byte + ch.len_utf8(),
            u16: self.u16 + ch.len_utf16(),
            char: self.char + 1,
        }
    }
}

/// Where a non-ASCII character starts and ends.
#[derive(Debug, Clone, Copy)]
struct Wide {
    start: Position,
    end: Position,
}

/// Position table of one text. Built once, then each conversion is a binary
/// search (or nothing, for ASCII text).
///
/// In every conversion, a position inside a character gives the character's
/// start, and one past the end of the text gives the text's length.
#[derive(Debug, Clone)]
pub struct Utf16Index {
    end: Position,
    /// Every non-ASCII character, in order. Around them, ASCII advances every
    /// unit by one.
    wide: Vec<Wide>,
}

impl Utf16Index {
    pub fn new(text: &str) -> Self {
        let mut wide = Vec::new();
        let mut at = Position::default();
        for ch in text.chars() {
            let start = at;
            at = at.after(ch);
            if !ch.is_ascii() {
                wide.push(Wide { start, end: at });
            }
        }
        Self { end: at, wide }
    }

    /// Length of the text in UTF-16 code units.
    pub fn u16_len(&self) -> u32 {
        narrow(self.end.u16)
    }

    /// Length of the text in code points.
    pub fn char_len(&self) -> u32 {
        narrow(self.end.char)
    }

    /// UTF-16 offset of a byte offset.
    pub fn to_u16(&self, byte: usize) -> u32 {
        narrow(self.convert(byte, |p| p.byte, |p| p.u16))
    }

    /// Byte offset of a UTF-16 offset.
    pub fn to_byte(&self, u16: u32) -> usize {
        self.convert(u16 as usize, |p| p.u16, |p| p.byte)
    }

    /// Code point offset of a byte offset.
    pub fn byte_to_char(&self, byte: usize) -> u32 {
        narrow(self.convert(byte, |p| p.byte, |p| p.char))
    }

    /// Byte offset of a code point offset.
    pub fn char_to_byte(&self, char: u32) -> usize {
        self.convert(char as usize, |p| p.char, |p| p.byte)
    }

    /// Code point offset of a UTF-16 offset.
    pub fn u16_to_char(&self, u16: u32) -> u32 {
        narrow(self.convert(u16 as usize, |p| p.u16, |p| p.char))
    }

    /// UTF-16 offset of a code point offset.
    pub fn char_to_u16(&self, char: u32) -> u32 {
        narrow(self.convert(char as usize, |p| p.char, |p| p.u16))
    }

    fn convert(
        &self,
        at: usize,
        from: fn(&Position) -> usize,
        to: fn(&Position) -> usize,
    ) -> usize {
        if at >= from(&self.end) {
            return to(&self.end);
        }
        let started = self.wide.partition_point(|w| from(&w.start) <= at);
        let Some(last) = started.checked_sub(1).and_then(|i| self.wide.get(i)) else {
            return at;
        };
        if at < from(&last.end) {
            to(&last.start)
        } else {
            to(&last.end) + (at - from(&last.end))
        }
    }
}

/// Offsets leave the process as `u32`. A text over 4 GiB does not get here, and
/// if it did the offset would stop at the limit instead of wrapping around.
fn narrow(offset: usize) -> u32 {
    u32::try_from(offset).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    /// Every character boundary converts between all three units like the
    /// standard library counts them.
    fn check_boundaries(text: &str) {
        let index = Utf16Index::new(text);
        assert_eq!(index.u16_len() as usize, text.encode_utf16().count());
        assert_eq!(index.char_len() as usize, text.chars().count());
        for (byte, _) in text.char_indices().chain([(text.len(), ' ')]) {
            let expected = text[..byte].encode_utf16().count() as u32;
            assert_eq!(index.to_u16(byte), expected, "{text:?} byte {byte}");
            assert_eq!(index.to_byte(expected), byte, "{text:?} u16 {expected}");
            let chars = text[..byte].chars().count() as u32;
            assert_eq!(index.byte_to_char(byte), chars, "{text:?} byte {byte}");
            assert_eq!(index.char_to_byte(chars), byte, "{text:?} char {chars}");
            assert_eq!(
                index.u16_to_char(expected),
                chars,
                "{text:?} u16 {expected}"
            );
            assert_eq!(index.char_to_u16(chars), expected, "{text:?} char {chars}");
        }
    }

    #[test]
    fn ascii_is_identity() {
        check_boundaries("Hello, world.");
        let index = Utf16Index::new("abc");
        assert_eq!(index.to_u16(2), 2);
        assert_eq!(index.to_byte(1), 1);
    }

    #[test]
    fn accents_take_two_bytes_and_one_unit() {
        let text = "Ação é útil";
        check_boundaries(text);
        let index = Utf16Index::new(text);
        // "é" starts at byte 7 ("Ação " is 7 bytes) and unit 5.
        assert_eq!(index.to_u16(7), 5);
        assert_eq!(index.to_byte(5), 7);
        // "útil" starts after "é ".
        assert_eq!(index.to_u16(10), 7);
        assert_eq!(index.to_byte(7), 10);
    }

    #[test]
    fn emoji_take_four_bytes_and_two_units() {
        let text = "Oi 👋🏽 tudo bem? 🇧🇷!";
        check_boundaries(text);
        let index = Utf16Index::new(text);
        // "👋" is bytes 3..7 and units 3..5.
        assert_eq!(index.to_u16(3), 3);
        assert_eq!(index.to_u16(7), 5);
        // Inside the surrogate pair: the character's start.
        assert_eq!(index.to_byte(4), 3);
        // Inside the UTF-8 bytes: the character's start.
        assert_eq!(index.to_u16(5), 3);
    }

    #[test]
    fn cjk_and_mixed_text() {
        check_boundaries("中文、日本語のテキスト。");
        check_boundaries("Alta de 12,5% - São Paulo 😀 fim");
        check_boundaries("");
    }

    #[test]
    fn past_the_end_clamps_to_the_length() {
        let index = Utf16Index::new("né😀");
        assert_eq!(index.to_u16(100), 4);
        assert_eq!(index.to_byte(100), 7);
        assert_eq!(index.byte_to_char(100), 3);
        assert_eq!(index.char_to_byte(100), 7);
        assert_eq!(index.u16_to_char(100), 3);
        assert_eq!(index.char_to_u16(100), 4);
    }

    #[test]
    fn emoji_are_one_code_point_and_two_units() {
        let index = Utf16Index::new("né😀!");
        assert_eq!(index.u16_to_char(4), 3);
        assert_eq!(index.char_to_u16(3), 4);
        assert_eq!(index.char_to_byte(3), 7);
        // Inside the surrogate pair and inside the UTF-8 bytes.
        assert_eq!(index.u16_to_char(3), 2);
        assert_eq!(index.byte_to_char(5), 2);
    }

    proptest! {
        #[test]
        fn boundaries_convert_between_all_units(text in any::<String>()) {
            check_boundaries(&text);
        }

        #[test]
        fn any_offset_converts_to_the_start_of_its_character(
            text in any::<String>(),
            byte in 0usize..300,
        ) {
            let index = Utf16Index::new(&text);
            let start = text.floor_char_boundary(byte);
            prop_assert_eq!(index.to_byte(index.to_u16(byte)), start);
            prop_assert_eq!(index.char_to_byte(index.byte_to_char(byte)), start);
        }

        #[test]
        fn conversions_never_go_backwards(text in any::<String>(), a in 0u32..300, b in 0u32..300) {
            let index = Utf16Index::new(&text);
            let (a, b) = (a.min(b), a.max(b));
            prop_assert!(index.to_u16(a as usize) <= index.to_u16(b as usize));
            prop_assert!(index.to_byte(a) <= index.to_byte(b));
            prop_assert!(index.byte_to_char(a as usize) <= index.byte_to_char(b as usize));
            prop_assert!(index.char_to_byte(a) <= index.char_to_byte(b));
            prop_assert!(index.u16_to_char(a) <= index.u16_to_char(b));
            prop_assert!(index.char_to_u16(a) <= index.char_to_u16(b));
        }
    }
}
