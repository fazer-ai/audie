//! Where a sentence too long for a chunk is cut.

use std::ops::Range;

use super::{ChunkLimits, trim_range};
use crate::normalizer::for_language;
use crate::pronunciation::match_spans;
use crate::speech::SpeechRules;

/// Finds the cuts of one text. Positions are bytes of it.
pub(super) struct Cutter<'a> {
    text: &'a str,
    /// What no cut may fall strictly inside, sorted and without overlaps.
    protected: Vec<Range<usize>>,
}

impl<'a> Cutter<'a> {
    /// Protects the dictionary terms of `rules`, what their normalizers read as
    /// one piece, and dotted tokens (`fazer.ai`, `U.S.A.`, `3.5`, `e.g.`).
    pub(super) fn new(text: &'a str, rules: &SpeechRules) -> Self {
        let mut spans = match_spans(text, &rules.dictionary);
        spans.extend(
            rules
                .normalized_languages()
                .filter_map(for_language)
                .flat_map(|normalizer| normalizer.protected_spans(text))
                .filter(|span| !span.is_empty() && span.end <= text.len()),
        );
        spans.extend(dotted_tokens(text));
        Self {
            text,
            protected: merge_overlapping(spans),
        }
    }

    /// The span `at` falls strictly inside. A binary search: the splitter asks
    /// at nearly every character, and a long selection can hold thousands of
    /// spans.
    fn span_around(&self, at: usize) -> Option<&Range<usize>> {
        let after = self.protected.partition_point(|span| span.start < at);
        let span = self.protected.get(after.checked_sub(1)?)?;
        (at < span.end).then_some(span)
    }

    /// Whether a sentence cannot end at `at`: inside a protected span or a
    /// number. sentencex ends one after any full-width stop, as in "３．５".
    pub(super) fn joins_sentences(&self, at: usize) -> bool {
        self.cuts_span(at) || self.inside_number(at)
    }

    /// Whether a cut at `at` falls inside a protected span.
    fn cuts_span(&self, at: usize) -> bool {
        self.span_around(at).is_some()
    }

    pub(super) fn trimmed(&self, range: Range<usize>) -> Range<usize> {
        trim_range(self.text, range)
    }

    /// Bytes at the start of `range` that belong to the text before it: marks
    /// that follow another mark, and closing brackets and quotes.
    pub(super) fn trailing_marks(&self, range: Range<usize>) -> usize {
        let slice = &self.text[range];
        slice.len() - slice.trim_start_matches(follows_mark).len()
    }

    fn before(&self, at: usize) -> Option<char> {
        self.text[..at].chars().next_back()
    }

    fn after(&self, at: usize) -> Option<char> {
        self.text[at..].chars().next()
    }

    /// Where the next chunk of `rest` (a sentence or what is left of it) ends.
    /// The whole of `rest` when it fits the budget (in characters) and the hard
    /// limit. Otherwise its last clause boundary within both. Without one, a
    /// `rest` longer than the hard limit is cut by [`Self::hard_cut`].
    pub(super) fn piece_end(
        &self,
        rest: Range<usize>,
        budget: usize,
        limits: ChunkLimits,
    ) -> usize {
        let hard_limit = self
            .text
            .floor_char_boundary(rest.start + limits.hard_limit);
        let by_chars = self.text[rest.clone()]
            .char_indices()
            .nth(budget)
            .map_or(rest.end, |(i, _)| rest.start + i);
        let within = by_chars.min(hard_limit);
        if within >= rest.end {
            return rest.end;
        }
        if let Some(end) = self.clause_end(rest.start..within) {
            return end;
        }
        if rest.end <= hard_limit {
            return rest.end;
        }
        self.hard_cut(rest, hard_limit)
    }

    /// The end of the last clause of `within`. Kokoro's split points are tried
    /// in order (`:;`, then `,—`), as its `waterfall_last` does. An ASCII mark
    /// counts only before a space, so "3,5" and "10:30" stay whole, and the
    /// closing quotes after a full-width mark stay with it.
    fn clause_end(&self, within: Range<usize>) -> Option<usize> {
        [":;：；", ",—，、"].into_iter().find_map(|marks| {
            self.text[within.clone()]
                .char_indices()
                .rev()
                .filter(|(_, ch)| marks.contains(*ch))
                .map(|(i, ch)| (within.start + i + ch.len_utf8(), ch))
                .find_map(|(end, ch)| {
                    if ch.is_ascii() {
                        let spaced = self.after(end).is_some_and(char::is_whitespace);
                        return (spaced && !self.cuts_span(end)).then_some(end);
                    }
                    if self.separates_digits(end) {
                        return None;
                    }
                    let end = end + self.trailing_marks(end..self.text.len());
                    (end <= within.end && !self.cuts_span(end)).then_some(end)
                })
        })
    }

    /// Where a `rest` longer than the hard limit with no clause boundary is
    /// cut: its last space at or before `limit`, else the last character
    /// boundary before it that splits nothing (see [`Self::splits_nothing`]).
    /// Only a protected span longer than the limit moves the cut past it.
    fn hard_cut(&self, rest: Range<usize>, limit: usize) -> usize {
        let last_cut = |good: &dyn Fn(usize) -> bool| {
            self.text[rest.start..limit]
                .char_indices()
                .rev()
                .map(|(i, _)| rest.start + i)
                .find(|&at| at > rest.start && good(at))
        };
        let at_space = |at| self.after(at).is_some_and(char::is_whitespace) && !self.cuts_span(at);
        if let Some(at) = last_cut(&at_space) {
            return at;
        }
        if limit > rest.start && self.splits_nothing(limit) {
            return limit;
        }
        if let Some(at) = last_cut(&|at| self.splits_nothing(at)) {
            return at;
        }
        let end = self
            .span_around(limit)
            .map_or(limit, |span| span.end.min(rest.end));
        if end > rest.start { end } else { rest.end }
    }

    /// Whether a cut at `at` keeps protected spans, numbers, ASCII tokens and
    /// runs of marks whole.
    fn splits_nothing(&self, at: usize) -> bool {
        !self.cuts_span(at)
            && !self.inside_number(at)
            && !self.inside_ascii_token(at)
            && !self.after(at).is_some_and(follows_mark)
    }

    /// Whether `at` is inside a number: between two digits, or next to a
    /// separator with digits around it.
    fn inside_number(&self, at: usize) -> bool {
        let digit = |c: Option<char>| c.is_some_and(is_digit);
        (digit(self.before(at)) && digit(self.after(at)))
            || self.separates_digits(at)
            || self
                .after(at)
                .is_some_and(|c| self.separates_digits(at + c.len_utf8()))
    }

    /// Whether the character before `end` is a separator between two digits, as
    /// in "3,5" and "１２，３４５".
    fn separates_digits(&self, end: usize) -> bool {
        let Some(mark) = self.before(end).filter(|c| is_number_separator(*c)) else {
            return false;
        };
        self.after(end).is_some_and(is_digit)
            && self.before(end - mark.len_utf8()).is_some_and(is_digit)
    }

    /// Whether `at` falls between two ASCII characters that are not
    /// whitespace, as inside a number, a time or a dotted token (`10:30`,
    /// `3.5`, `fazer.ai`). A text without spaces is cut between its own
    /// characters, never inside such a token.
    fn inside_ascii_token(&self, at: usize) -> bool {
        let token = |c: Option<char>| c.is_some_and(|c| c.is_ascii_graphic());
        token(self.before(at)) && token(self.after(at))
    }
}

/// ASCII and full-width digits.
fn is_digit(c: char) -> bool {
    matches!(c, '0'..='9' | '０'..='９')
}

/// What separates the digits of an amount or of a time.
fn is_number_separator(c: char) -> bool {
    matches!(c, '.' | ',' | '．' | '，' | '：')
}

/// A character no sentence and no chunk starts with: a full-width or typographic
/// sentence or clause mark, or a closing bracket or quote. ASCII marks are left
/// to the sentence rules, since "." and '"' also start things.
fn follows_mark(c: char) -> bool {
    matches!(
        c,
        '。' | '！'
            | '？'
            | '．'
            | '｡'
            | '…'
            | '‥'
            | '।'
            | '，'
            | '、'
            | '；'
            | '：'
            | '」'
            | '』'
            | '）'
            | '】'
            | '〉'
            | '》'
            | '〕'
            | '］'
            | '｝'
            | '｣'
            | '”'
            | '’'
            | '»'
    )
}

/// `1.2` and `2.3` of `1.2.3`, and the like: a dot with a letter or a digit on
/// each side.
fn dotted_tokens(text: &str) -> impl Iterator<Item = Range<usize>> {
    text.match_indices('.').filter_map(|(at, dot)| {
        let end = at + dot.len();
        let before = text[..at].chars().next_back()?;
        let after = text[end..].chars().next()?;
        (before.is_alphanumeric() && after.is_alphanumeric())
            .then(|| at - before.len_utf8()..end + after.len_utf8())
    })
}

/// Overlapping spans joined into one (`1.2` and `2.3` of `1.2.3`), so a cut
/// moved past a span never lands inside the next one.
fn merge_overlapping(mut spans: Vec<Range<usize>>) -> Vec<Range<usize>> {
    spans.sort_by_key(|span| (span.start, span.end));
    let mut merged: Vec<Range<usize>> = Vec::with_capacity(spans.len());
    for span in spans {
        match merged.last_mut() {
            Some(last) if span.start < last.end => last.end = last.end.max(span.end),
            _ => merged.push(span),
        }
    }
    merged
}
