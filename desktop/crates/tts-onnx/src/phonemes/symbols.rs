//! From the International Phonetic Alphabet of espeak-ng to the symbols Kokoro-82M was trained on.
//! The tables are misaki's (`EspeakFallback` for English, `EspeakG2P` for the others). What is left
//! outside the vocabulary (the ties, `-`, the pauses `_`) is not spoken, so nothing here drops it.

/// In this order, since a pair has to go before its letters.
const ENGLISH: &[(&str, &str)] = &[
    ("ʔˌn\u{0329}", "ʔn"),
    ("ʔn\u{0329}", "ʔn"),
    ("a^ɪ", "I"),
    ("a^ʊ", "W"),
    ("d^ʒ", "ʤ"),
    ("e^ɪ", "A"),
    ("t^ʃ", "ʧ"),
    ("ɔ^ɪ", "Y"),
    ("ə^l", "ᵊl"),
    ("ʲo", "jo"),
    ("ʲə", "jə"),
    ("e", "A"),
    ("ʲ", ""),
    ("ɚ", "əɹ"),
    ("r", "ɹ"),
    ("x", "k"),
    ("ç", "k"),
    ("ɐ", "ə"),
    ("ɬ", "l"),
    ("\u{0303}", ""),
];

const BRITISH: &[(&str, &str)] = &[("e^ə", "ɛː"), ("iə", "ɪə"), ("ə^ʊ", "Q")];

const AMERICAN: &[(&str, &str)] = &[
    ("o^ʊ", "O"),
    ("ɜːɹ", "ɜɹ"),
    ("ɜː", "ɜɹ"),
    ("ɪə", "iə"),
    ("ː", ""),
];

const ENGLISH_LAST: &[(&str, &str)] = &[("o", "ɔ"), ("ɾ", "T"), ("ʔ", "t")];

const TIED: &[(&str, &str)] = &[
    ("a^ɪ", "I"),
    ("a^ʊ", "W"),
    ("d^z", "ʣ"),
    ("d^ʒ", "ʤ"),
    ("e^ɪ", "A"),
    ("o^ʊ", "O"),
    ("s^s", "S"),
    ("t^s", "ʦ"),
    ("t^ʃ", "ʧ"),
    ("ɔ^ɪ", "Y"),
    ("ə^ʊ", "Q"),
    // The ASCII letter for the phonetic one.
    ("g", "ɡ"),
];

/// English for Kokoro-82M. The lines of one answer are one line with spaces between them.
pub(super) fn english(ipa: &str, british: bool) -> String {
    let lines: Vec<&str> = ipa
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let ipa = replaced(without_language_flags(&lines.join(" ")), ENGLISH);
    let accent = if british { BRITISH } else { AMERICAN };
    replaced(replaced(syllabic_to_schwa(&ipa), accent), ENGLISH_LAST)
}

/// Any other language, for a model that expects misaki's symbols.
pub(super) fn tied(ipa: &str) -> String {
    replaced(without_language_flags(ipa), TIED)
}

fn replaced(ipa: String, table: &[(&str, &str)]) -> String {
    table
        .iter()
        .fold(ipa, |ipa, (from, to)| ipa.replace(from, to))
}

/// A consonant that is a syllable by itself (marked with U+0329) gets a schwa before it.
fn syllabic_to_schwa(ipa: &str) -> String {
    let mut out: Vec<char> = Vec::with_capacity(ipa.len());
    for ch in ipa.chars() {
        if ch != '\u{0329}' {
            out.push(ch);
        } else if let Some(consonant) = out.pop() {
            if !consonant.is_whitespace() {
                out.push('ᵊ');
            }
            out.push(consonant);
        }
    }
    out.into_iter().collect()
}

/// Drops the marks of a change of language inside a text, such as `(en)`, tied (`(e^n)`) or not.
fn without_language_flags(ipa: &str) -> String {
    let mut out = String::with_capacity(ipa.len());
    let mut rest = ipa;
    while let Some(open) = rest.find('(') {
        let (before, flag) = rest.split_at(open);
        out.push_str(before);
        rest = match flag.find(')') {
            Some(close) if is_language_code(&flag[1..close]) => &flag[close + 1..],
            _ => {
                out.push('(');
                &flag[1..]
            }
        };
    }
    out.push_str(rest);
    out
}

fn is_language_code(text: &str) -> bool {
    let code = text.replace('^', "");
    (2..=12).contains(&code.len())
        && code
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

#[cfg(test)]
mod tests {
    use super::super::vocab;
    use super::*;

    fn spoken(symbols: &str) -> String {
        let in_vocabulary = |ch: &char| vocab::id(*ch).is_some();
        symbols.chars().filter(in_vocabulary).collect()
    }

    /// What misaki 0.9.4 makes of the tied phonemes espeak-ng 1.52 gives for a word.
    #[test]
    fn english_words_come_out_as_misaki_writes_them() {
        for (ipa, misaki) in [
            ("wˈɔːɾɚ", "wˈɔTəɹ"),
            ("bˈʌʔn\u{0329}", "bˈʌtn"),
            ("bˈɑːɾə^l", "bˈɑTᵊl"),
            ("t^ʃˈe^ɪn", "ʧˈAn"),
            ("nˈa^ʊ", "nˈW"),
            ("bˈɔ^ɪ", "bˈY"),
            ("d^ʒˈʌd^ʒ", "ʤˈʌʤ"),
            ("t^ʃˈɜːt^ʃ", "ʧˈɜɹʧ"),
            ("ɡˈo^ʊ", "ɡˈO"),
            ("kjˈʊ^ɹɹi^əs", "kjˈʊɹɹiəs"),
            ("hˈɪstɚɹi", "hˈɪstəɹɹi"),
            ("bˈɑːx", "bˈɑk"),
            ("bˈɒtl\u{0329}", "bˈɒtᵊl"),
        ] {
            assert_eq!(spoken(&english(ipa, false)), misaki, "{ipa}");
        }
        for (ipa, misaki) in [
            ("wˈɔːtə", "wˈɔːtə"),
            ("hˈe^ə", "hˈAə"),
            ("nˈi^ə", "nˈiə"),
            ("ɡˈə^ʊ", "ɡˈQ"),
            ("nˈe^ɪt^ʃə", "nˈAʧə"),
            ("flˈuː", "flˈuː"),
        ] {
            assert_eq!(spoken(&english(ipa, true)), misaki, "{ipa}");
        }
    }

    #[test]
    fn english_answers_of_several_lines_are_one() {
        assert_eq!(
            spoken(&english("fˈɜːst\n sˈɛkənd\n", true)),
            "fˈɜːst sˈɛkənd"
        );
        assert_eq!(spoken(&english("ɐ_ kˈæt", false)), "ə kˈæt");
    }

    #[test]
    fn tied_letters_become_the_symbols_of_the_model() {
        for (ipa, symbols) in [
            ("sˈe^ɪ pˈa^ɪ mˈa^ʊ eɾˈɔ^ɪ", "sˈA pˈI mˈW eɾˈY"),
            ("t^ʃˈiæ d^ʒˈiæ", "ʧˈiæ ʤˈiæ"),
            ("nˈɐ^̃ʊ^̃", "nˈɐ̃ʊ̃"),
            ("(e^n)mˈi^ːt^ʃɪŋ(p^t-b^r)", "mˈiːʧɪŋ"),
            ("gˈato-ɡato", "ɡˈatoɡato"),
        ] {
            assert_eq!(spoken(&tied(ipa)), symbols, "{ipa}");
        }
    }

    #[test]
    fn only_language_codes_are_dropped() {
        for (ipa, kept) in [
            ("mɔ̃ (^e^n^)kəm(^f^r) e", "mɔ̃ kəm e"),
            ("(a) b", "(a) b"),
            ("(ˈa", "(ˈa"),
            ("(x(en)y", "(xy"),
        ] {
            assert_eq!(without_language_flags(ipa), kept, "{ipa}");
        }
    }
}
