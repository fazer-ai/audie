//! Stutters and spaces.

/// Digits said aloud. Three in a row are part of a phone number, not a stutter.
const SPOKEN_DIGITS: &[&str] = &[
    "zero", "um", "uma", "dois", "duas", "três", "quatro", "cinco", "seis", "meia", "sete", "oito",
    "nove", "oh", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
];

/// Writes a word said three times or more in a row only once, and every run of white space as a
/// single space. Twice is left alone: "muito muito" and "no no" are how people talk.
#[must_use]
pub fn collapse_repeats(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut kept: Vec<&str> = Vec::with_capacity(words.len());
    for run in words.chunk_by(|a, b| a.to_lowercase() == b.to_lowercase()) {
        let word = run[0].to_lowercase();
        let is_stutter = run.len() >= 3
            && word.chars().all(char::is_alphabetic)
            && !SPOKEN_DIGITS.contains(&word.as_str());
        kept.extend(if is_stutter { &run[..1] } else { run });
    }
    kept.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_or_more_become_one() {
        for (text, collapsed) in [
            ("w wh wh wh wh wh why", "w wh why"),
            ("I I I I think so so so so", "I think so"),
            (
                "data doc doc doc doc documentation.",
                "data doc documentation.",
            ),
            ("No NO no NO no", "No"),
            ("eu eu eu acho que não não não", "eu acho que não"),
        ] {
            assert_eq!(collapse_repeats(text), collapsed);
        }
    }

    #[test]
    fn two_stay_and_so_do_numbers() {
        for text in [
            "no no is fine",
            "ficou muito muito bom",
            "ligue nove nove nove meia meia meia",
            "10 10 10",
        ] {
            assert_eq!(collapse_repeats(text), text);
        }
    }

    #[test]
    fn spaces_are_single_and_never_at_the_ends() {
        assert_eq!(
            collapse_repeats("  Hello    world\n test "),
            "Hello world test"
        );
        assert_eq!(collapse_repeats("   "), "");
    }
}
