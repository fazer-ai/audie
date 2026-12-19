//! Converts text positions between UTF-8 bytes (Rust) and UTF-16 code units
//! (JavaScript, the Apple marker ranges, the hosted voice's word offsets).

/// A non-ASCII character: where it starts on both sides and its widths.
#[derive(Debug, Clone, Copy)]
struct Wide {
    byte: usize,
    u16: u32,
    utf8_len: u8,
    utf16_len: u8,
}

/// Position table of one text. Built once, then each conversion is a binary
/// search (or nothing, for ASCII text).
#[derive(Debug, Clone)]
pub struct Utf16Index {
    byte_len: usize,
    u16_len: u32,
    /// Every non-ASCII character, in order. Around them, ASCII advances both
    /// sides by one.
    wide: Vec<Wide>,
}

impl Utf16Index {
    pub fn new(text: &str) -> Self {
        let mut wide = Vec::new();
        let mut u16_at = 0u32;
        for (byte, ch) in text.char_indices() {
            if !ch.is_ascii() {
                wide.push(Wide {
                    byte,
                    u16: u16_at,
                    utf8_len: ch.len_utf8() as u8,
                    utf16_len: ch.len_utf16() as u8,
                });
            }
            u16_at += ch.len_utf16() as u32;
        }
        Self {
            byte_len: text.len(),
            u16_len: u16_at,
            wide,
        }
    }

    /// Length of the text in UTF-16 code units.
    pub fn u16_len(&self) -> u32 {
        self.u16_len
    }

    /// UTF-16 offset of a byte offset. A byte inside a character gives the
    /// character's start, and one past the end gives the length.
    pub fn to_u16(&self, byte: usize) -> u32 {
        if byte >= self.byte_len {
            return self.u16_len;
        }
        let idx = self.wide.partition_point(|w| w.byte <= byte);
        let Some(w) = idx.checked_sub(1).map(|i| self.wide[i]) else {
            return byte as u32;
        };
        let char_end = w.byte + w.utf8_len as usize;
        if byte < char_end {
            w.u16
        } else {
            w.u16 + w.utf16_len as u32 + (byte - char_end) as u32
        }
    }

    /// Byte offset of a UTF-16 offset. An offset inside a surrogate pair
    /// gives the character's start, and one past the end gives the length.
    pub fn to_byte(&self, u16: u32) -> usize {
        if u16 >= self.u16_len {
            return self.byte_len;
        }
        let idx = self.wide.partition_point(|w| w.u16 <= u16);
        let Some(w) = idx.checked_sub(1).map(|i| self.wide[i]) else {
            return u16 as usize;
        };
        let char_end = w.u16 + w.utf16_len as u32;
        if u16 < char_end {
            w.byte
        } else {
            w.byte + w.utf8_len as usize + (u16 - char_end) as usize
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every character boundary converts both ways like `encode_utf16`.
    fn check_boundaries(text: &str) {
        let index = Utf16Index::new(text);
        assert_eq!(index.u16_len() as usize, text.encode_utf16().count());
        for (byte, _) in text.char_indices().chain([(text.len(), ' ')]) {
            let expected = text[..byte].encode_utf16().count() as u32;
            assert_eq!(index.to_u16(byte), expected, "{text:?} byte {byte}");
            assert_eq!(index.to_byte(expected), byte, "{text:?} u16 {expected}");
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
    }
}
