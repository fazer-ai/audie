use std::io::{self, BufRead, Write};

/// Words of no language, said after each segment. Its phonemes in the output mean that the answer
/// to the segment is over, since espeak-ng gives none, one or several lines for a line of text.
const END_OF_ANSWER: &str = "zuquexi vobujaq zuquexi vobujaq";

/// espeak-ng reads a line in pieces of 999 bytes, which could cut a word or a character in two.
const LONGEST_LINE: usize = 900;

/// The lines exchanged with one running espeak-ng: a line of text in, lines of phonemes out.
pub(super) struct Conversation<W, R> {
    input: W,
    output: R,
    /// How this voice says [`END_OF_ANSWER`].
    end: Vec<u8>,
}

impl<W: Write, R: BufRead> Conversation<W, R> {
    /// Opens the conversation, which also proves that the program answers.
    pub(super) fn open(input: W, output: R) -> io::Result<Self> {
        let mut opened = Self {
            input,
            output,
            end: Vec::new(),
        };
        opened.say(&[END_OF_ANSWER])?;
        opened.end = opened.hear()?;
        if opened.end.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "no phonemes for a known text",
            ));
        }
        Ok(opened)
    }

    /// The phonemes of `segment`, one line for each clause found in it.
    pub(super) fn ask(&mut self, segment: &str) -> io::Result<String> {
        // A line break inside would shift every answer after it, and a NUL would hide the rest.
        let segment = segment.replace(char::is_control, " ");
        let mut answer = String::new();
        // One line at a time, since the program would wait for its output to be read and this for its
        // input to be taken.
        for line in lines_of(&segment) {
            self.say(&[line, END_OF_ANSWER])?;
            loop {
                let heard = self.hear()?;
                if heard == self.end {
                    break;
                }
                if !answer.is_empty() {
                    answer.push('\n');
                }
                answer.push_str(&String::from_utf8_lossy(&heard));
            }
        }
        Ok(answer)
    }

    fn say(&mut self, lines: &[&str]) -> io::Result<()> {
        let mut said = lines.join("\n");
        said.push('\n');
        self.input.write_all(said.as_bytes())?;
        self.input.flush()
    }

    fn hear(&mut self) -> io::Result<Vec<u8>> {
        let mut line = Vec::new();
        if self.output.read_until(b'\n', &mut line)? == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(line.trim_ascii().to_vec())
    }
}

/// `text` in lines of at most [`LONGEST_LINE`] bytes, cut at a space, or inside a word only when the
/// word is longer than a line.
fn lines_of(mut text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    while text.len() > LONGEST_LINE {
        let limit = text.floor_char_boundary(LONGEST_LINE);
        let cut = text[..limit].rfind(' ').filter(|at| *at > 0);
        let (line, rest) = text.split_at(cut.unwrap_or(limit));
        lines.push(line);
        text = rest.trim_start_matches(' ');
    }
    lines.push(text);
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufReader;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct Said(Arc<Mutex<Vec<u8>>>);

    impl Said {
        fn lines(&self) -> Vec<String> {
            let bytes = self.0.lock().unwrap().clone();
            let text = String::from_utf8(bytes).unwrap();
            text.lines().map(str::to_owned).collect()
        }
    }

    impl Write for Said {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().write(bytes)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    type Talk = Conversation<Said, BufReader<&'static [u8]>>;

    fn open(output: &'static str) -> io::Result<(Talk, Said)> {
        let said = Said::default();
        let output = BufReader::new(output.as_bytes());
        Ok((Conversation::open(said.clone(), output)?, said))
    }

    #[test]
    fn an_answer_ends_at_the_known_words_however_many_lines_it_takes() {
        let (mut talk, said) = open("END\nolˈa\nEND\n\nEND\nˈũ\ndˈojs\nEND\nEND\n").unwrap();
        assert_eq!(talk.ask("olá").unwrap(), "olˈa");
        assert_eq!(talk.ask("###").unwrap(), "");
        assert_eq!(talk.ask("um dois").unwrap(), "ˈũ\ndˈojs");
        assert_eq!(talk.ask("").unwrap(), "");
        let asked = said.lines();
        assert_eq!(asked[1], "olá");
        assert!([0, 2, 4, 6, 8].iter().all(|at| asked[*at] == END_OF_ANSWER));
    }

    #[test]
    fn a_line_break_in_a_segment_does_not_shift_the_answers() {
        let (mut talk, said) = open("END\na\nEND\n").unwrap();
        talk.ask("um\ndois\0três").unwrap();
        assert_eq!(said.lines()[1], "um dois três");
        assert_eq!(said.lines().len(), 3);
    }

    #[test]
    fn a_program_that_ends_is_an_error_and_not_an_empty_answer() {
        assert_eq!(
            open("").err().map(|e| e.kind()),
            Some(io::ErrorKind::UnexpectedEof)
        );
        assert_eq!(
            open("\n").err().map(|e| e.kind()),
            Some(io::ErrorKind::InvalidData)
        );
        let (mut talk, _) = open("END\nhalf an answer\n").unwrap();
        assert_eq!(
            talk.ask("x").unwrap_err().kind(),
            io::ErrorKind::UnexpectedEof
        );
    }

    #[test]
    fn long_segments_go_in_lines_cut_at_spaces() {
        let text = "ação ".repeat(400);
        let text = text.trim_end();
        let lines = lines_of(text);
        assert!(lines.len() > 1);
        assert!(lines.iter().all(|line| line.len() <= LONGEST_LINE));
        assert_eq!(lines.join(" "), text);
        // One word longer than a line is cut between characters.
        let word = "ã".repeat(1_000);
        let lines = lines_of(&word);
        assert!(lines.iter().all(|line| line.len() <= LONGEST_LINE));
        assert_eq!(lines.concat(), word);
        assert_eq!(lines_of(""), [""]);
    }
}
