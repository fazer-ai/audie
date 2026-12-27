use std::ops::Range;

use cosmic_text::{
    Attrs, Buffer, Cursor, Family, FontSystem, LayoutGlyph, LayoutRun, Metrics, Shaping,
    SwashImage, Weight, Wrap,
};

use super::{Fonts, TextStyle};

/// The room a text has, in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Limit {
    pub width: f32,
    /// What does not fit in them ends in an ellipsis. `None` keeps all the text.
    pub lines: Option<usize>,
}

/// A text set in lines, in pixels.
pub(crate) struct Block {
    buffer: Buffer,
    /// Where each paragraph starts, in bytes of the text.
    paragraphs: Vec<usize>,
    pub width: f32,
    pub line_height: f32,
    baseline: f32,
    pub lines: usize,
}

/// A piece of a marked word: a word cut by a line break has two.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Mark {
    pub line: usize,
    pub x: f32,
    pub width: f32,
}

impl Block {
    pub(crate) fn new(
        fonts: &mut Fonts,
        text: &str,
        style: TextStyle,
        limit: Limit,
        scale: f32,
    ) -> Self {
        let whole = Self::set(fonts, text, style, limit.width, scale);
        let Some(lines) = limit.lines.filter(|lines| *lines < whole.lines) else {
            return whole;
        };
        // The ellipsis of cosmic-text leaves a space at the start of the line it cuts.
        let mut kept = whole.end_of(lines);
        loop {
            let start = text.get(..kept).unwrap_or_default().trim_end();
            let cut = Self::set(fonts, &format!("{start}…"), style, limit.width, scale);
            let Some((last, _)) = start.char_indices().next_back() else {
                return cut;
            };
            if cut.lines <= lines {
                return cut;
            }
            kept = last;
        }
    }

    fn set(fonts: &mut Fonts, text: &str, style: TextStyle, width: f32, scale: f32) -> Self {
        let system = fonts.system();
        // cosmic-text panics on a computer with no font at all. The icons still say what goes on.
        let shape = |buffer: &mut Buffer, system: &mut FontSystem| {
            if !system.db().is_empty() {
                buffer.shape_until_scroll(system, false);
            }
        };
        // Whole pixels, so every line falls on them the same way.
        let line_height = (style.line_height * scale).round();
        let metrics = Metrics::new(style.size * scale, line_height);
        let attrs = Attrs::new()
            .family(Family::SansSerif)
            .weight(Weight(style.weight));
        let mut buffer = Buffer::new_empty(metrics);
        buffer.set_wrap(Wrap::WordOrGlyph);
        buffer.set_size(Some((width * scale).floor()), None);
        buffer.set_text(text, &attrs, Shaping::Advanced, None);
        shape(&mut buffer, system);

        let width = buffer
            .layout_runs()
            .map(|run| run.line_w)
            .fold(0.0, f32::max)
            .ceil();
        // Text from right to left hangs from the far side of the room it was given.
        if buffer.layout_runs().any(|run| run.rtl) {
            buffer.set_size(Some(width), None);
            shape(&mut buffer, system);
        }
        // A line with another script in it would sit higher or lower than the others.
        let mut plain = Buffer::new_empty(metrics);
        plain.set_text("x", &attrs, Shaping::Advanced, None);
        shape(&mut plain, system);
        let baseline = plain.layout_runs().next().map_or(0.0, |run| run.line_y);

        let paragraphs = buffer
            .lines
            .iter()
            .scan(0, |next, line| {
                let start = *next;
                *next += line.text().len() + line.ending().as_str().len();
                Some(start)
            })
            .collect();
        let lines = buffer.layout_runs().count().max(1);
        Self {
            buffer,
            paragraphs,
            width,
            line_height,
            // Down, since the middle of the letters is already below the middle of the line.
            baseline: baseline.floor(),
            lines,
        }
    }

    /// Where the text of the first `lines` ends, in bytes.
    fn end_of(&self, lines: usize) -> usize {
        self.buffer
            .layout_runs()
            .take(lines)
            .last()
            .map_or(0, |run| {
                let end = run.glyphs.iter().map(|glyph| glyph.end).max();
                self.start_of(&run) + end.unwrap_or_default()
            })
    }

    fn start_of(&self, run: &LayoutRun<'_>) -> usize {
        self.paragraphs.get(run.line_i).copied().unwrap_or_default()
    }

    /// Where a piece of the text is, in reading order. Empty when it is not in the text.
    pub(crate) fn marks(&self, bytes: &Range<usize>) -> Vec<Mark> {
        let (start, end) = (self.cursor(bytes.start), self.cursor(bytes.end));
        self.buffer
            .layout_runs()
            .enumerate()
            // `highlight` takes any other paragraph for one in the middle of the range.
            .filter(|(_, run)| (start.line..=end.line).contains(&run.line_i))
            .flat_map(|(line, run)| {
                run.highlight(start, end)
                    .map(move |(x, width)| Mark { line, x, width })
            })
            .collect()
    }

    fn cursor(&self, byte: usize) -> Cursor {
        let paragraph = self
            .paragraphs
            .partition_point(|start| *start <= byte)
            .saturating_sub(1);
        let start = self.paragraphs.get(paragraph).copied().unwrap_or_default();
        Cursor::new(paragraph, byte - start)
    }

    /// Calls `put` with each glyph of `lines`, the pixel it goes on and whether it is part of `word`.
    pub(crate) fn glyphs(
        &self,
        fonts: &mut Fonts,
        origin: (f32, f32),
        lines: Range<usize>,
        word: Option<&Range<usize>>,
        mut put: impl FnMut(&SwashImage, i32, i32, bool),
    ) {
        let runs = self.buffer.layout_runs().enumerate();
        for (line, run) in runs.skip(lines.start).take(lines.len()) {
            let baseline = line as f32 * self.line_height + self.baseline;
            let at = (origin.0, origin.1 + baseline);
            for glyph in run.glyphs {
                let marked = word.is_some_and(|word| self.is_in(&run, glyph, word));
                if let Some((image, x, y)) = fonts.glyph(glyph, at) {
                    put(image, x, y, marked);
                }
            }
        }
    }

    fn is_in(&self, run: &LayoutRun<'_>, glyph: &LayoutGlyph, word: &Range<usize>) -> bool {
        let start = self.start_of(run);
        start + glyph.start < word.end && start + glyph.end > word.start
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STYLE: TextStyle = TextStyle {
        size: 13.0,
        line_height: 20.0,
        weight: 400,
    };

    fn block(text: &str, width: f32, lines: Option<usize>, scale: f32) -> Block {
        let mut fonts = Fonts::load();
        Block::new(&mut fonts, text, STYLE, Limit { width, lines }, scale)
    }

    fn word(text: &str, word: &str) -> Range<usize> {
        let start = text.find(word).unwrap();
        start..start + word.len()
    }

    #[test]
    fn a_text_is_as_wide_as_it_needs_and_never_wider_than_its_room() {
        let text = "uma frase que não cabe numa linha tão curta";
        let short = block("uma", 200.0, None, 2.0);
        assert!(short.width > 0.0 && short.width < 100.0);
        assert_eq!((short.lines, short.line_height), (1, 40.0));
        let long = block(text, 100.0, None, 2.0);
        assert!(long.lines > 1 && long.width <= 200.0, "{}", long.width);
    }

    #[test]
    fn what_does_not_fit_in_the_lines_is_cut() {
        let text = "uma frase que não cabe numa linha tão curta";
        let cut = block(text, 100.0, Some(1), 1.0);
        assert_eq!(cut.lines, 1);
        assert!(cut.width <= 100.0);
        assert!(cut.marks(&word(text, "curta")).is_empty());
        let two = block(text, 100.0, Some(2), 1.0);
        assert_eq!(two.lines, 2);
        let next = two.buffer.layout_runs().nth(1).unwrap();
        assert_eq!(next.glyphs[0].x, 0.0);
        assert!(!next.text[next.glyphs[0].start..].starts_with(' '));
        assert!(next.text.ends_with('…'));
    }

    #[test]
    fn a_word_is_found_on_its_line() {
        let text = "primeira linha\nsegunda\r\n\nquarta e última";
        let block = block(text, 300.0, None, 1.0);
        assert_eq!(block.lines, 4);
        for (wanted, line) in [("primeira", 0), ("linha", 0), ("segunda", 1), ("última", 3)] {
            let marks = block.marks(&word(text, wanted));
            assert_eq!(marks.len(), 1, "{wanted}");
            assert_eq!(marks[0].line, line, "{wanted}");
        }
        let first = block.marks(&word(text, "primeira"))[0];
        let next = block.marks(&word(text, "linha"))[0];
        assert_eq!(first.x, 0.0);
        assert!(next.x > first.x + first.width);
        // The bytes of every line ending before it count.
        let last = block.marks(&word(text, "quarta"))[0];
        let alone = self::block("quarta", 300.0, None, 1.0);
        assert_eq!(last.x, 0.0);
        assert!((last.width - alone.width).abs() < 1.0);
    }

    #[test]
    fn a_computer_with_no_font_gets_no_text() {
        let limit = Limit {
            width: 100.0,
            lines: Some(1),
        };
        let block = Block::new(&mut Fonts::none(), "um texto", STYLE, limit, 1.0);
        assert_eq!((block.width, block.lines), (0.0, 1));
        assert!(block.marks(&(0..2)).is_empty());
    }

    #[test]
    fn a_word_from_right_to_left_is_on_the_right() {
        let text = "مرحبا بالعالم";
        let block = block(text, 300.0, None, 1.0);
        let first = block.marks(&word(text, "مرحبا"))[0];
        let last = block.marks(&word(text, "بالعالم"))[0];
        assert!(first.x > last.x);
        assert!(first.x + first.width <= block.width + 0.5);
    }

    #[test]
    fn a_word_cut_by_a_line_break_has_two_pieces() {
        let text = "inconstitucionalissimamente";
        let block = block(text, 60.0, None, 1.0);
        let marks = block.marks(&(0..text.len()));
        assert!(marks.len() > 1);
        assert!(
            marks
                .iter()
                .enumerate()
                .all(|(line, mark)| mark.line == line)
        );
    }

    #[test]
    fn a_range_out_of_the_text_marks_nothing() {
        let block = block("curto", 100.0, None, 1.0);
        assert!(block.marks(&(400..410)).is_empty());
    }

    #[test]
    fn a_line_with_another_script_sits_like_the_others() {
        let text = "xis\nxis 日本語 हिन्दी مرحبا\nxis";
        let mut fonts = Fonts::load();
        let limit = Limit {
            width: 300.0,
            lines: None,
        };
        let block = Block::new(&mut fonts, text, STYLE, limit, 2.0);
        let mut tops = Vec::new();
        for line in 0..3 {
            let mut first = None;
            block.glyphs(
                &mut fonts,
                (0.0, 0.0),
                line..line + 1,
                None,
                |_, _, y, _| {
                    first.get_or_insert(y);
                },
            );
            tops.push(first.unwrap());
        }
        assert_eq!((tops[1] - tops[0], tops[2] - tops[1]), (40, 40));
    }

    #[test]
    fn only_the_glyphs_of_the_word_are_marked() {
        let text = "um\ndois três";
        let mut fonts = Fonts::load();
        let limit = Limit {
            width: 200.0,
            lines: None,
        };
        let block = Block::new(&mut fonts, text, STYLE, limit, 1.0);
        let (mut marked, mut others) = (0, 0);
        let word = word(text, "dois");
        block.glyphs(
            &mut fonts,
            (0.0, 0.0),
            0..2,
            Some(&word),
            |_, _, _, is_marked| {
                if is_marked { marked += 1 } else { others += 1 }
            },
        );
        assert_eq!(marked, 4);
        assert!(others >= 6);
    }
}
