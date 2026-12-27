use super::vocab;

/// The phonemes of a passage, in the symbols of the model.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Heard {
    pub(super) sounds: Vec<Sound>,
    /// The phonemes of each word spoken, which may be more or fewer than the words written.
    pub(super) words: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Sound {
    pub(super) id: i64,
    /// Its word in [`Heard::words`]. None for the space between two.
    pub(super) word: Option<usize>,
}

impl Heard {
    /// `symbols` are phonemes with a space between words. A new line ends a word and is not spoken,
    /// and neither is what is not in the vocabulary.
    pub(super) fn new(symbols: &str) -> Self {
        let mut heard = Self::default();
        for line in symbols.lines().map(str::trim) {
            for (at, word) in line.split(' ').enumerate() {
                if at > 0 {
                    heard.push(' ', None);
                }
                let spoken: String = word.chars().filter(|c| vocab::id(*c).is_some()).collect();
                if spoken.is_empty() {
                    continue;
                }
                for phoneme in spoken.chars() {
                    heard.push(phoneme, Some(heard.words.len()));
                }
                heard.words.push(spoken);
            }
        }
        heard
    }

    fn push(&mut self, phoneme: char, word: Option<usize>) {
        let sound = vocab::id(phoneme).map(|id| Sound { id, word });
        self.sounds.extend(sound);
    }
}
