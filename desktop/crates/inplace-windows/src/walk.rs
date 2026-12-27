//! From a place in the text of the app to the passage that covers it.
//!
//! A passage only moves by the app's own characters, and apps do not agree on what one is: letters
//! as the user sees them in Chromium and WPF, UTF-16 units in Notepad, neither in the old Notepad.
//! So a move is a guess, checked against the text it gives and corrected until it is right. Each
//! word is reached from the one before it, since a long move costs the app a lot more than a short
//! one.

use std::collections::VecDeque;
use std::ops::Range;

use audie_inplace::SurfaceError;
use unicode_segmentation::UnicodeSegmentation;

use crate::align::{Aligned, is_blank};
use crate::host::{Answer, End, Passage};

/// How many words are kept to be asked about again and to start from. Each one is an object the app
/// has to keep up to date.
const KEPT: usize = 32;
/// How many times a guess is corrected.
const CORRECTIONS: usize = 10;

struct Placed<P> {
    /// In the text of the app, in bytes.
    span: Range<usize>,
    /// `None` when no passage covers exactly it.
    passage: Option<P>,
}

pub(crate) struct Walk<P> {
    text: Aligned,
    selection: P,
    placed: VecDeque<Placed<P>>,
}

impl<P: Passage> Walk<P> {
    /// `selection` covers the whole of `text`.
    pub(crate) fn new(text: Aligned, selection: P) -> Self {
        Self {
            text,
            selection,
            placed: VecDeque::new(),
        }
    }

    pub(crate) fn selection(&self) -> &P {
        &self.selection
    }

    /// The passage of a UTF-16 range of the text that is read, `Ok(None)` when it is only spaces.
    /// `late` tells when to give up: what was found by then is not kept.
    pub(crate) fn place(
        &mut self,
        read: Range<u32>,
        late: &dyn Fn() -> bool,
    ) -> Answer<Option<&P>> {
        let Some(span) = self.text.span(read) else {
            return Ok(None);
        };
        let at = match self.placed.iter().position(|p| p.span == span) {
            Some(at) => at,
            None => {
                let passage = self.reach(&span, late)?;
                if self.placed.len() == KEPT {
                    self.placed.pop_front();
                }
                self.placed.push_back(Placed { span, passage });
                self.placed.len() - 1
            }
        };
        let passage = self.placed.get(at).and_then(|p| p.passage.as_ref());
        passage.map(Some).ok_or(SurfaceError::Failed)
    }

    /// Tries again the words that no passage covered: the app may have built its text since.
    pub(crate) fn forget_missing(&mut self) {
        self.placed.retain(|p| p.passage.is_some());
    }

    fn reach(&self, span: &Range<usize>, late: &dyn Fn() -> bool) -> Answer<Option<P>> {
        let before = self
            .placed
            .iter()
            .filter(|p| p.span.end <= span.start)
            .filter_map(|p| Some((p.span.end, p.passage.as_ref()?)))
            .max_by_key(|(end, _)| *end);
        // From the end of the word before, or from the start of the selection.
        let (at, through) = match before {
            Some((end, passage)) => {
                let through = passage.copy()?;
                through.meet(End::First, passage, End::Last)?;
                (end, through)
            }
            None => {
                let through = self.selection.copy()?;
                through.meet(End::Last, &self.selection, End::First)?;
                (0, through)
            }
        };
        let app = self.text.app();
        let (Some(up_to), Some(word)) = (app.get(at..span.end), app.get(span.clone())) else {
            return Ok(None);
        };
        if !stretch(&through, End::Last, up_to, late)? {
            return Ok(None);
        }
        // The word is what is left when the other end comes back from there.
        let passage = through;
        passage.meet(End::First, &passage, End::Last)?;
        Ok(stretch(&passage, End::First, word, late)?.then_some(passage))
    }
}

/// Moves `end` of an empty passage away until it covers `target`, spaces aside.
fn stretch<P: Passage>(
    passage: &P,
    end: End,
    target: &str,
    late: &dyn Fn() -> bool,
) -> Answer<bool> {
    let away = match end {
        End::First => -1,
        End::Last => 1,
    };
    let want = letters(target);
    let mut by = count(target);
    for _ in 0..CORRECTIONS {
        if late() {
            return Err(SurfaceError::Failed);
        }
        if passage.step(end, by * away)? == 0 {
            return Ok(false);
        }
        let text = passage.text()?;
        let got = letters(&text);
        by = if got == want {
            // Spaces past the word would widen its rectangle.
            match -count(edge_blanks(&text, end)) {
                0 => return Ok(true),
                back => back,
            }
        } else if let Some(missing) = missing(&want, &got, end) {
            // The app counts in smaller pieces than it was taken for.
            length(missing.encode_utf16().count())
        } else {
            -(count(&got) - count(&want)).max(1)
        };
    }
    Ok(false)
}

/// What `got` lacks of `want` on the side of `end`, `None` when it is not a part of it. The app may
/// have stopped in the middle of an emoji.
fn missing<'a>(want: &'a str, got: &str, end: End) -> Option<&'a str> {
    let half = char::REPLACEMENT_CHARACTER;
    match end {
        End::First => want.strip_suffix(got.trim_start_matches(half)),
        End::Last => want.strip_prefix(got.trim_end_matches(half)),
    }
    .filter(|missing| !missing.is_empty())
}

fn letters(text: &str) -> String {
    text.chars().filter(|c| !is_blank(*c)).collect()
}

/// Characters as the user sees them, the closest there is to how most apps count.
fn count(text: &str) -> i32 {
    length(text.graphemes(true).count())
}

fn length(count: usize) -> i32 {
    i32::try_from(count).unwrap_or(i32::MAX)
}

/// The spaces of `text` at one end.
fn edge_blanks(text: &str, end: End) -> &str {
    match end {
        End::First => &text[..text.len() - text.trim_start_matches(is_blank).len()],
        End::Last => &text[text.trim_end_matches(is_blank).len()..],
    }
}
