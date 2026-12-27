//! The fonts of the words of one selection. Chromium does not name them, so words around the one
//! being read are placed and set in the installed fonts ([`Guesser`]).

use std::collections::HashSet;
use std::ops::Range;
use std::time::Duration;

use audie_inplace::font_match::{MIN_SAMPLES, Seen, sample_ranges};
use audie_inplace::ink::WordFont;
use audie_inplace::space::{AxPoints, Rect};
use audie_user_text::UserText;

use crate::font_guess::Guesser;
use crate::host::{Host, RunFont, Style};

/// How many times words are sampled: at the first word, and at a style none of them had.
const MAX_SAMPLINGS: usize = 4;

/// How long a sampling may take. The thread that asks also follows the reading, and what was placed
/// by then is used.
const SAMPLING_LIMIT: Duration = Duration::from_millis(250);

/// Taller than this many times its font, a rectangle holds a word broken over two lines.
const ONE_LINE: f64 = 1.75;

pub(super) struct Placed {
    pub rect: Rect<AxPoints>,
    pub text: UserText,
    pub font: RunFont,
}

impl Placed {
    fn style(&self) -> Style {
        Style {
            size: self.font.size,
            bold: self.font.bold,
            italic: self.font.italic,
        }
    }

    fn seen(&self) -> Seen {
        Seen {
            w: self.rect.w,
            h: self.rect.h,
        }
    }

    /// Whether the word tells something about its font: Chromium gives an emoji no width.
    fn is_sample(&self) -> bool {
        self.font.name.is_none()
            && !self.rect.is_empty()
            && self.rect.h <= self.font.size * ONE_LINE
            && !self.text.is_blank()
    }
}

pub(super) struct PageFonts {
    text: UserText,
    guesser: Guesser,
    /// The words that words were sampled around.
    sampled_from: Vec<u32>,
    /// Where the words sampled start, so that none counts twice.
    sampled: HashSet<u32>,
}

impl PageFonts {
    pub(super) fn new(text: UserText) -> Self {
        Self {
            text,
            guesser: Guesser::default(),
            sampled_from: Vec::new(),
            sampled: HashSet::new(),
        }
    }

    /// The font the page names, or the installed one that its words are found to be in.
    pub(super) fn font<H: Host>(
        &mut self,
        host: &H,
        range: Range<u32>,
        place: impl Fn(Range<u32>) -> Option<Placed>,
    ) -> Option<WordFont> {
        let start = range.start;
        let word = place(range)?;
        if let Some(name) = word.font.name {
            return Some(WordFont {
                name,
                size: word.font.size,
                baseline: None,
            });
        }
        let style = word.style();
        if self.guesser.samples(style) < MIN_SAMPLES
            && self.sampled_from.len() < MAX_SAMPLINGS
            && !self.sampled_from.contains(&start)
        {
            self.sampled_from.push(start);
            self.sample(host, start, place);
        }
        // The words of the selection are split at spaces, so none of them may be in the style of
        // this one, as after a hyphen: it is then its own first sample.
        if self.guesser.samples(style) == 0 {
            self.add(start, &word);
        }
        let font = self.guesser.font(host, style, &word.text, word.seen());
        if font.is_none() {
            tracing::debug!(
                size = style.size,
                width = word.rect.w,
                height = word.rect.h,
                "in-place highlight: no installed font lands on the word"
            );
        }
        font
    }

    fn sample<H: Host>(
        &mut self,
        host: &H,
        from: u32,
        place: impl Fn(Range<u32>) -> Option<Placed>,
    ) {
        let started = host.now();
        for range in sample_ranges(self.text.expose(), from) {
            if host.now().saturating_duration_since(started) >= SAMPLING_LIMIT {
                break;
            }
            let start = range.start;
            if !self.sampled.contains(&start)
                && let Some(word) = place(range)
            {
                self.add(start, &word);
            }
        }
    }

    fn add(&mut self, start: u32, word: &Placed) {
        if word.is_sample() && self.sampled.insert(start) {
            self.guesser
                .add(word.style(), word.text.clone(), word.seen());
        }
    }
}
