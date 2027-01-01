//! In many fonts a zero looks like the letter O. Around it is what tells one from the other, and
//! "14h3o" would be read letter by letter.

pub(crate) fn corrected(text: &str) -> String {
    let words: Vec<String> = text.split(' ').map(word).collect();
    words.join(" ")
}

fn word(word: &str) -> String {
    let is_mark = |c: char| !c.is_alphanumeric();
    let core = word.trim_matches(is_mark);
    let digits = core.replace(['o', 'O'], "0");
    if digits != core
        && core.contains(|c: char| c.is_ascii_digit())
        && !is_ordinal(core)
        && is_number(&digits)
    {
        return word.replacen(core, &digits, 1);
    }
    // "v0o", but not "v0" nor "B2".
    let is_word = core.chars().count() > 2
        && core.starts_with(char::is_alphabetic)
        && core.chars().all(|c| c.is_alphabetic() || c == '0');
    if core.contains('0') && is_word {
        let is_upper = !core.contains(char::is_lowercase);
        return word.replace('0', if is_upper { "O" } else { "o" });
    }
    word.to_owned()
}

/// "1o" and "15o" are how many people write first and fifteenth, and a number has its zeros alike.
fn is_ordinal(core: &str) -> bool {
    core.strip_suffix(['o', 'O'])
        .is_some_and(|number| number.bytes().all(|b| b.is_ascii_digit()))
}

/// Two digits at the end of a time, or digits only.
fn is_number(core: &str) -> bool {
    let is_digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    if let Some((hour, minute)) = core.split_once(['h', ':']) {
        return is_digits(hour) && hour.len() < 3 && minute.len() == 2 && is_digits(minute);
    }
    core.len() > 2 && core.split(['.', ',']).all(is_digits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zero_between_digits_is_not_a_letter() {
        for (read, meant) in [
            ("às 14h3o.", "às 14h30."),
            ("at 1o:3o in", "at 10:30 in"),
            ("em 2o20,", "em 2020,"),
            ("1.o50 itens", "1.050 itens"),
            ("1.5oo itens", "1.500 itens"),
            ("3oo", "300"),
            ("2,5o", "2,50"),
        ] {
            assert_eq!(corrected(read), meant);
        }
    }

    #[test]
    fn a_letter_between_letters_is_not_a_zero() {
        assert_eq!(corrected("O v0o das"), "O voo das");
        assert_eq!(corrected("v00"), "voo");
        assert_eq!(corrected("N0VO"), "NOVO");
    }

    #[test]
    fn what_is_right_stays() {
        for text in [
            "o 1o lugar",
            "o 10o lugar,",
            "15o andar",
            "ART. 25O",
            "o 100o dia",
            "v0.1",
            "v0",
            "CO2",
            "10h30",
            "R2D0",
            "B0 é",
            "9h15",
            "os 3 o 2",
        ] {
            assert_eq!(corrected(text), text);
        }
    }
}
