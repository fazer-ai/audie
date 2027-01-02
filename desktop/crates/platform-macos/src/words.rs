//! Whether the place of a word in a line is its own.
//!
//! Vision may give the place of a whole line, or of two words, for each of the words in it.

use audie_platform::picture::{Line, Word};

/// Two words share at most this part of the narrower one, which slanted letters do.
const SHARED: f64 = 0.3;
/// The letters of a word are at most this much wider than the ones of its line.
const WIDER: f64 = 2.5;

/// The `words` of `line`, with `text` in it, that are where they say.
pub(crate) fn sure(words: Vec<Word>, line: &Line, text: &str) -> Vec<Word> {
    let letter = line.width / text.chars().count().max(1) as f64;
    let is_sure = |at: usize, word: &Word| {
        let letters = text
            .get(word.range.clone())
            .map_or(0, |word| word.chars().count());
        let middle = word.top + word.height / 2.0;
        let others = words.iter().enumerate().filter(|&(other, _)| other != at);
        word.width > 0.0
            && word.width < (letters as f64 + 1.0) * letter * WIDER
            && (line.top..line.top + line.height).contains(&middle)
            && others.fold(true, |sure, (_, other)| {
                let end = (word.left + word.width).min(other.left + other.width);
                let shared = end - word.left.max(other.left);
                sure && shared <= word.width.min(other.width) * SHARED
            })
    };
    let sure: Vec<bool> = words
        .iter()
        .enumerate()
        .map(|(at, word)| is_sure(at, word))
        .collect();
    let words = words.into_iter().zip(sure);
    words
        .filter_map(|(word, sure)| sure.then_some(word))
        .collect()
}

#[cfg(test)]
mod tests {
    use audie_user_text::UserText;

    use super::*;

    fn kept(text: &str, places: &[(f64, f64)]) -> Vec<String> {
        let line = Line {
            text: UserText::new(text),
            left: 0.0,
            top: 10.0,
            width: 100.0,
            height: 20.0,
            words: Vec::new(),
        };
        let words = text.split(' ').zip(places).map(|(word, &(left, width))| {
            let start = word.as_ptr() as usize - text.as_ptr() as usize;
            Word {
                range: start..start + word.len(),
                left,
                top: 10.0,
                width,
                height: 20.0,
            }
        });
        let words = sure(words.collect(), &line, text);
        words
            .iter()
            .map(|word| text[word.range.clone()].to_owned())
            .collect()
    }

    #[test]
    fn words_side_by_side_are_all_kept() {
        let places = [(0.0, 42.0), (41.0, 9.0), (60.0, 40.0)];
        assert_eq!(kept("Bom e claro", &places), ["Bom", "e", "claro"]);
    }

    #[test]
    fn words_in_the_same_place_are_left_out() {
        let places = [(0.0, 60.0), (0.0, 60.0), (65.0, 35.0)];
        assert_eq!(kept("duas em uma", &places), ["uma"]);
    }

    #[test]
    fn a_word_in_the_place_of_the_line_is_left_out() {
        assert!(kept("a", &[(0.0, 0.0)]).is_empty());
        assert!(kept("um texto bem comprido aqui", &[(0.0, 100.0)]).is_empty());
    }
}
