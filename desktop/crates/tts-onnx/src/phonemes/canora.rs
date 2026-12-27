//! Words espeak-ng misreads in Portuguese, written the way Canora's own pipeline hands them over
//! (`RESPELL` in its `g2p_pt.py`, Apache-2.0, EmpirioLabs.ai LLC).

use super::units::Unit;

const RESPELLED: &[(&str, &str)] = &[
    ("byte", "baite"),
    ("bytes", "baites"),
    ("quilobyte", "quilobaite"),
    ("quilobytes", "quilobaites"),
    ("megabyte", "megabaite"),
    ("megabytes", "megabaites"),
    ("gigabyte", "gigabaite"),
    ("gigabytes", "gigabaites"),
    ("terabyte", "terabaite"),
    ("terabytes", "terabaites"),
    ("et cetera", "etecétera"),
    ("fahrenheit", "fárenraite"),
    ("celsius", "célsius"),
    ("underline", "ãnderlaine"),
    ("versus", "vérsus"),
    ("onu", "onú"),
    ("usp", "úspi"),
    ("puc", "púqui"),
    ("mec", "méqui"),
    ("cep", "cépi"),
    ("pib", "píbi"),
    ("ong", "ôngui"),
    ("ongs", "ônguis"),
    ("sesc", "séski"),
    ("enem", "eném"),
    ("aids", "áidis"),
    ("covid", "covídi"),
    ("unicamp", "unicâmpi"),
    ("unesp", "unéspi"),
    ("unifesp", "unifésspi"),
    ("fuvest", "fuvésti"),
    ("masp", "máspi"),
    ("uerj", "uérj"),
    ("psol", "pessól"),
    ("inep", "inépi"),
    ("ufba", "úfiba"),
    ("fapesp", "fapéspi"),
    ("sabesp", "sabéspi"),
    ("brics", "bríquis"),
    ("pec", "péqui"),
];

/// The words of a passage as espeak-ng should get them. Whole words only, in any case, and whatever
/// wraps a word (`'MEC'`, `[USP]`) stays around it. Two words written as one cover both in the text.
pub(super) fn respell(units: &[Unit]) -> Vec<Unit> {
    // Alone, these are read as the name of the letter.
    if let [unit] = units {
        match unit.text.as_str() {
            "é" | "É" => return vec![with_text(unit, "éh")],
            "e" | "E" => return vec![with_text(unit, "i")],
            _ => {}
        }
    }
    let mut out = Vec::with_capacity(units.len());
    let mut rest = units;
    while let [first, after @ ..] = rest {
        if let [second, after @ ..] = after
            && let Some(pair) = pair(first, second)
        {
            out.push(pair);
            rest = after;
        } else {
            out.push(single(first));
            rest = after;
        }
    }
    out
}

fn with_text(unit: &Unit, text: &str) -> Unit {
    Unit {
        text: text.to_owned(),
        range: unit.range.clone(),
    }
}

fn single(unit: &Unit) -> Unit {
    let (before, word, after) = peel(&unit.text);
    match respelling(word) {
        Some(respelled) => with_text(unit, &format!("{before}{respelled}{after}")),
        None => unit.clone(),
    }
}

fn pair(first: &Unit, second: &Unit) -> Option<Unit> {
    let (before, one, "") = peel(&first.text) else {
        return None;
    };
    let ("", two, after) = peel(&second.text) else {
        return None;
    };
    let respelled = respelling(&format!("{one} {two}"))?;
    Some(Unit {
        text: format!("{before}{respelled}{after}"),
        range: first.range.start..second.range.end,
    })
}

fn respelling(word: &str) -> Option<&'static str> {
    let word = word.to_lowercase();
    RESPELLED
        .iter()
        .find(|(written, _)| *written == word)
        .map(|(_, respelled)| *respelled)
}

/// What is before a word, the word, and what is after it. The word goes from its first letter or
/// digit to the last one, with the accents written after it as characters of their own.
fn peel(text: &str) -> (&str, &str, &str) {
    let Some(start) = text.find(char::is_alphanumeric) else {
        return (text, "", "");
    };
    let (before, rest) = text.split_at(start);
    let after_last = rest.trim_end_matches(|ch: char| !ch.is_alphanumeric());
    let after = rest[after_last.len()..].trim_start_matches(is_accent);
    let (word, after) = rest.split_at(rest.len() - after.len());
    (before, word, after)
}

/// The blocks of combining marks that text in the Latin alphabet uses.
fn is_accent(ch: char) -> bool {
    matches!(ch, '\u{0300}'..='\u{036F}' | '\u{1AB0}'..='\u{1AFF}' | '\u{1DC0}'..='\u{1DFF}' | '\u{20D0}'..='\u{20FF}' | '\u{FE20}'..='\u{FE2F}')
}

#[cfg(test)]
mod tests {
    use super::super::units::{joined, split};
    use super::*;

    fn respelled(text: &str) -> String {
        split(text)
            .iter()
            .filter_map(|part| part.words())
            .map(|units| joined(&respell(units)))
            .collect()
    }

    #[test]
    fn words_are_respelled_whole_and_in_any_case() {
        for (text, expected) in [
            ("é", "éh"),
            ("É", "éh"),
            ("E", "i"),
            ("e então", "e então"),
            ("dez Megabytes por segundo", "dez megabaites por segundo"),
            ("a ONU e o MEC", "a onú e o méqui"),
            ("bytecode", "bytecode"),
            ("livros et cetera e tal", "livros etecétera e tal"),
        ] {
            assert_eq!(respelled(text), expected, "{text}");
        }
    }

    #[test]
    fn a_word_inside_quotes_or_brackets_is_respelled() {
        for (text, expected) in [
            (
                "a \u{2018}ONU\u{2019} e o 'MEC'",
                "a \u{2018}onú\u{2019} e o 'méqui'",
            ),
            ("[USP]", "[úspi]"),
            ("\u{2018}et cetera\u{2019}", "\u{2018}etecétera\u{2019}"),
            ("'et' cetera", "'et' cetera"),
            ("ONU#\u{FE0F}\u{20E3}", "onú#\u{FE0F}\u{20E3}"),
        ] {
            assert_eq!(respelled(text), expected, "{text}");
        }
    }

    #[test]
    fn an_accent_of_its_own_makes_another_word() {
        for text in ["onu\u{0301}", "et cetera\u{0301}", "et ceterá", "'", "#"] {
            assert_eq!(respelled(text), text);
        }
    }

    #[test]
    fn two_words_written_as_one_cover_both() {
        let text = "a 'et cetera' b";
        let parts = split(text);
        let units = respell(parts[0].words().unwrap());
        let ranges: Vec<&str> = units.iter().map(|u| &text[u.range.clone()]).collect();
        assert_eq!(ranges, ["a", "'et cetera'", "b"]);
    }
}
