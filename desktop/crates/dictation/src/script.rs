//! Scripts written without spaces between words.

/// Whether `c` belongs to a script that puts no space between words, or is its punctuation.
/// Hangul is not here: Korean uses spaces.
pub(crate) fn is_unspaced(c: char) -> bool {
    matches!(u32::from(c),
        0x0e00..=0x0eff // Thai, Lao
        | 0x1000..=0x109f | 0xa9e0..=0xa9ff | 0xaa60..=0xaa7f // Myanmar
        | 0x1780..=0x17ff | 0x19e0..=0x19ff // Khmer
        | 0x2e80..=0x312f // CJK radicals, punctuation, kana, Bopomofo
        | 0x31a0..=0x31bf | 0x31f0..=0x31ff // Bopomofo and kana extensions
        | 0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xf900..=0xfaff // Han
        | 0xff00..=0xffef // full-width forms
        | 0x1b000..=0x1b16f // historic kana
        | 0x20000..=0x3ffff // Han outside the first plane
    )
}
