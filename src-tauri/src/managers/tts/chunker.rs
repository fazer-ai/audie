//! Planning a text into the chunks a read synthesizes one by one: one
//! sentence per chunk, never cut inside a span read as one piece.

use super::*;
use crate::timeline::{ChunkText, Edit, OffsetMap, ReadPlan};

/// Chunk sizes after the ramp: the budget a sentence is cut to at its
/// clauses, and the length no chunk passes.
#[derive(Clone, Copy, Debug)]
pub(super) struct ChunkLimits {
    pub(super) target: usize,
    pub(super) hard_limit: usize,
}

/// For engines that return each chunk whole: a chunk must be synthesized
/// before it plays, so chunks stay short.
pub(super) const BUFFERED_CHUNK_LIMITS: ChunkLimits = ChunkLimits {
    target: 260,
    hard_limit: 320,
};

/// For engines that stream: a chunk starts playing with its first audio, so
/// a longer sentence can stay whole. Kept close to the buffered limits.
pub(super) const STREAMING_CHUNK_LIMITS: ChunkLimits = ChunkLimits {
    target: 360,
    hard_limit: 440,
};

/// Overlapping spans joined into one (`1.2` and `2.3` of `1.2.3`), so a cut
/// moved past a span never lands inside the next one.
pub(super) fn merge_overlapping_spans(mut spans: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    spans.sort_unstable();
    let mut merged: Vec<(usize, usize)> = Vec::with_capacity(spans.len());
    for (start, end) in spans {
        match merged.last_mut() {
            Some((_, last_end)) if start < *last_end => *last_end = (*last_end).max(end),
            _ => merged.push((start, end)),
        }
    }
    merged
}

/// Byte spans of the text being split that no cut may fall strictly
/// inside. Splitters work on slices of that text and locate them by
/// address.
pub(super) struct Protected<'a> {
    text: &'a str,
    spans: &'a [(usize, usize)],
}

impl Protected<'_> {
    /// Offset of `slice` in the protected text, if it is a slice of it.
    fn base(&self, slice: &str) -> Option<usize> {
        let start = (slice.as_ptr() as usize).checked_sub(self.text.as_ptr() as usize)?;
        (start + slice.len() <= self.text.len()).then_some(start)
    }

    /// Whether cutting `slice` at `idx` falls inside a protected span.
    fn cuts(&self, slice: &str, idx: usize) -> bool {
        let Some(base) = self.base(slice) else {
            return false;
        };
        self.containing(base + idx).is_some()
    }

    /// The span `at` falls strictly inside. The spans are sorted and merged
    /// (see [`merge_overlapping_spans`]), so this is a binary search: the
    /// splitter asks at nearly every character, and a long selection can
    /// hold thousands of spans.
    fn containing(&self, at: usize) -> Option<(usize, usize)> {
        let after = self.spans.partition_point(|(start, _)| *start < at);
        let (start, end) = *self.spans.get(after.checked_sub(1)?)?;
        (start < at && at < end).then_some((start, end))
    }

    /// Whether a boundary between `prev_end` and `next_start` (offsets of
    /// the protected text, with only whitespace between them) falls inside
    /// a protected span.
    fn splits(&self, prev_end: usize, next_start: usize) -> bool {
        self.containing(prev_end).is_some() || self.containing(next_start).is_some()
    }

    /// `idx` moved to the end of the protected span it falls inside.
    fn past(&self, slice: &str, idx: usize) -> usize {
        let Some(base) = self.base(slice) else {
            return idx;
        };
        self.containing(base + idx)
            .map_or(idx, |(_, end)| (end - base).min(slice.len()))
    }
}

#[cfg(test)]
pub(super) fn normalize_text_whitespace(text: &str) -> String {
    let mut normalized = String::with_capacity(text.len());
    let mut in_whitespace = false;

    for ch in text.chars() {
        if ch.is_whitespace() {
            if !in_whitespace {
                normalized.push(' ');
                in_whitespace = true;
            }
        } else {
            normalized.push(ch);
            in_whitespace = false;
        }
    }

    normalized.trim().to_string()
}

pub(super) fn split_breaks_numeric_connector(text: &str, idx: usize) -> bool {
    if idx == 0 || idx >= text.len() {
        return false;
    }

    let prev = text[..idx].chars().next_back();
    let next = text[idx..].chars().next();

    // Split between "2" and ".0"
    let next_breaks = matches!(next, Some('.' | ','))
        && prev.map(|c| c.is_ascii_digit()).unwrap_or(false)
        && text[idx + next.unwrap().len_utf8()..]
            .chars()
            .next()
            .map(|c| c.is_ascii_digit())
            .unwrap_or(false);

    if next_breaks {
        return true;
    }

    // Split between "2." and "0"
    matches!(prev, Some('.' | ','))
        && next.map(|c| c.is_ascii_digit()).unwrap_or(false)
        && text[..idx - prev.unwrap().len_utf8()]
            .chars()
            .next_back()
            .map(|c| c.is_ascii_digit())
            .unwrap_or(false)
}

/// Longest first chunk of a planned read, in characters. Later chunks may
/// be as long as all the text queued before them (see [`plan_read`]).
pub(super) const FIRST_CHUNK_MAX_CHARS: usize = 60;

/// With [`ChunkOptions::join_short_sentences`], a sentence shorter than
/// this many characters is joined to the next one.
pub(super) const SHORT_SENTENCE_CHARS: usize = 40;

/// How [`plan_read`] cuts a text.
#[derive(Clone, Copy, Debug)]
pub(super) struct ChunkOptions<'a> {
    /// The main language of the read, which picks the sentence rules.
    pub(super) lang: Lang,
    /// `tts_shorten_first_chunk`: the first chunk is at most
    /// [`FIRST_CHUNK_MAX_CHARS`] and the budget grows with the queued text.
    pub(super) shorten_first_chunk: bool,
    pub(super) limits: ChunkLimits,
    /// Terms of the pronunciation dictionary, never cut.
    pub(super) dictionary: &'a [crate::pronunciation::PronunciationRule],
    /// Languages whose normalizer reads some spans as one piece, never cut.
    pub(super) normalizer_languages: &'a [Lang],
    /// For third party OpenAI-compatible engines: a sentence shorter than
    /// [`SHORT_SENTENCE_CHARS`] is joined to the next one, up to
    /// [`STREAMING_CHUNK_LIMITS`]`.target`. Off by default.
    pub(super) join_short_sentences: bool,
}

impl<'a> ChunkOptions<'a> {
    /// Options for a read in `lang`, with nothing protected and no joining.
    pub(super) fn new(lang: Lang, shorten_first_chunk: bool, limits: ChunkLimits) -> Self {
        Self {
            lang,
            shorten_first_chunk,
            limits,
            dictionary: &[],
            normalizer_languages: &[],
            join_short_sentences: false,
        }
    }
}

/// The sentencex code of a language: its tag reduced to two letters.
pub(super) fn sentence_language(lang: Lang) -> &'static str {
    let tag = lang.tag();
    tag.split('-').next().unwrap_or(tag)
}

/// Plans the read of `display` (the display text): one chunk per sentence,
/// with a sentence longer than the budget cut at its last clause boundary
/// inside the budget. Each chunk is a slice of the whitespace-collapsed
/// text, with its place in `display`.
///
/// The budget is [`FIRST_CHUNK_MAX_CHARS`] for the first chunk and then
/// the characters already queued, up to `limits.target`, so synthesis of a
/// chunk overlaps playback of the ones before it. Without
/// `shorten_first_chunk` it is `limits.target` from the start. No chunk is
/// longer than `limits.hard_limit` bytes: without a clause boundary, a
/// longer sentence is cut at its last space before the limit. No sentence
/// boundary and no cut falls inside a protected span (dictionary terms,
/// what a normalizer reads as one piece, dotted tokens).
pub(super) fn plan_read(display: &str, opts: ChunkOptions<'_>) -> ReadPlan {
    let collapsed = Collapsed::new(display);
    let w = collapsed.text.as_str();
    if w.is_empty() {
        return ReadPlan {
            display: display.to_string(),
            chunks: Vec::new(),
            sentences: Vec::new(),
        };
    }
    let extra: Vec<(usize, usize)> = opts
        .normalizer_languages
        .iter()
        .filter_map(|l| crate::normalizer::for_language(*l))
        .flat_map(|n| n.protected_spans(w))
        .collect();
    let spans = protected_spans(w, opts.dictionary, extra);
    let protected = Protected {
        text: w,
        spans: &spans,
    };

    let sentences = plan_sentences(
        display,
        &collapsed,
        sentence_language(opts.lang),
        &protected,
    );

    let mut pieces: Vec<Piece> = Vec::new();
    let mut queued_chars = 0usize;
    for sentence in &sentences {
        let (mut start, end) = (sentence.start, sentence.end);
        let first_piece = pieces.len();
        while start < end {
            let budget = chunk_budget(queued_chars, &opts);
            let rest = &w[start..end];
            let cut = piece_end(rest, budget, opts.limits, &protected);
            let piece = trim_range(w, start..start + cut);
            if !piece.is_empty() {
                queued_chars += w[piece.clone()].chars().count();
                pieces.push(Piece {
                    range: piece,
                    whole_sentence: false,
                });
            }
            start = trim_range(w, start + cut..end).start.max(start + cut);
        }
        if pieces.len() == first_piece + 1 {
            pieces[first_piece].whole_sentence = true;
        }
    }
    if opts.join_short_sentences {
        pieces = join_short(w, pieces, &opts);
    }

    let chunks = pieces
        .into_iter()
        .map(|piece| collapsed.chunk(display, piece.range))
        .collect();
    let sentences = sentences
        .into_iter()
        .map(|s| collapsed.display_range(s))
        .collect();
    ReadPlan {
        display: display.to_string(),
        chunks,
        sentences,
    }
}

/// A chunk being planned: bytes of the collapsed text.
struct Piece {
    range: std::ops::Range<usize>,
    /// The piece is a whole sentence (the sentence was not cut).
    whole_sentence: bool,
}

/// The most characters the next chunk may hold, with `queued` characters
/// already in chunks before it.
fn chunk_budget(queued: usize, opts: &ChunkOptions<'_>) -> usize {
    if opts.shorten_first_chunk {
        queued.clamp(
            FIRST_CHUNK_MAX_CHARS,
            opts.limits.target.max(FIRST_CHUNK_MAX_CHARS),
        )
    } else {
        opts.limits.target
    }
}

/// Joins each whole sentence shorter than [`SHORT_SENTENCE_CHARS`] to the
/// whole sentence after it, while the result fits in the streaming target,
/// the hard limit and the budget of the chunk.
fn join_short(w: &str, pieces: Vec<Piece>, opts: &ChunkOptions<'_>) -> Vec<Piece> {
    let max_bytes = STREAMING_CHUNK_LIMITS.target.min(opts.limits.hard_limit);
    let mut joined: Vec<Piece> = Vec::with_capacity(pieces.len());
    // Characters in the chunks before the one being joined.
    let mut queued = 0usize;
    // The length of the last sentence of the chunk being joined.
    let mut last_sentence_chars = usize::MAX;
    for piece in pieces {
        let chars = w[piece.range.clone()].chars().count();
        if let Some(prev) = joined.last_mut() {
            let candidate = &w[prev.range.start..piece.range.end];
            let fits = candidate.len() <= max_bytes
                && candidate.chars().count() <= chunk_budget(queued, opts);
            if prev.whole_sentence
                && piece.whole_sentence
                && last_sentence_chars < SHORT_SENTENCE_CHARS
                && fits
            {
                prev.range.end = piece.range.end;
                last_sentence_chars = chars;
                continue;
            }
            queued += w[prev.range.clone()].chars().count();
        }
        last_sentence_chars = if piece.whole_sentence {
            chars
        } else {
            usize::MAX
        };
        joined.push(piece);
    }
    joined
}

/// Where the next chunk of `rest` (a sentence or what is left of it) ends,
/// in bytes of `rest`. The whole of `rest` when it fits the budget and the
/// hard limit. Otherwise its last clause boundary within both, trying
/// `:;` first and then `,—`. Without one, a `rest` longer than the hard
/// limit is cut by [`hard_cut`].
fn piece_end(rest: &str, budget: usize, limits: ChunkLimits, protected: &Protected<'_>) -> usize {
    if let Some(end) = clause_end(rest, budget, limits.hard_limit, protected) {
        return end;
    }
    if rest.len() <= limits.hard_limit {
        return rest.len();
    }
    hard_cut(rest, limits.hard_limit, protected)
}

/// Where a `rest` longer than `hard_limit` bytes with no clause boundary is
/// cut: its last space at or before the limit, else the last character
/// boundary before it that splits neither a protected span nor a number.
/// Only a protected span longer than the limit moves the cut past it.
fn hard_cut(rest: &str, hard_limit: usize, protected: &Protected<'_>) -> usize {
    let limit = floor_char_boundary(rest, hard_limit);
    let space = rest[..limit]
        .char_indices()
        .rev()
        .find(|(idx, ch)| *idx > 0 && ch.is_whitespace() && !protected.cuts(rest, *idx))
        .map(|(idx, _)| idx);
    if let Some(idx) = space {
        return idx;
    }
    let boundary = (1..=limit).rev().find(|&idx| {
        rest.is_char_boundary(idx)
            && !protected.cuts(rest, idx)
            && !split_breaks_numeric_connector(rest, idx)
            && !inside_ascii_token(rest, idx)
    });
    if let Some(idx) = boundary {
        return idx;
    }
    let past = protected.past(rest, limit);
    if past == 0 || past > rest.len() {
        rest.len()
    } else {
        past
    }
}

/// Whether `idx` falls between two ASCII characters that are not
/// whitespace, as inside a number, a time or a dotted token (`10:30`,
/// `3.5`, `fazer.ai`). A text without spaces is cut between its own
/// characters, never inside such a token.
fn inside_ascii_token(text: &str, idx: usize) -> bool {
    let token = |c: Option<char>| c.is_some_and(|c| c.is_ascii_graphic());
    token(text[..idx].chars().next_back()) && token(text[idx..].chars().next())
}

/// The last character boundary of `text` at or before `at`.
fn floor_char_boundary(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// The byte just after the last clause boundary of `text` within `budget`
/// characters and `max_bytes` bytes, when `text` passes either. Kokoro's
/// split points are tried in order (`:;`, then `,—`), as its
/// `waterfall_last` does. An ASCII mark counts only before a space, so
/// "3,5" and "10:30" stay whole, and no cut falls inside a protected span.
fn clause_end(
    text: &str,
    budget: usize,
    max_bytes: usize,
    protected: &Protected<'_>,
) -> Option<usize> {
    let by_chars = text
        .char_indices()
        .nth(budget)
        .map_or(text.len(), |(i, _)| i);
    let limit = floor_char_boundary(text, by_chars.min(max_bytes));
    if limit >= text.len() {
        return None;
    }
    [":;：；", ",—，、"].into_iter().find_map(|marks| {
        text[..limit].char_indices().rev().find_map(|(i, ch)| {
            let end = i + ch.len_utf8();
            let boundary = marks.contains(ch)
                && (!ch.is_ascii() || text[end..].starts_with(char::is_whitespace))
                && !protected.cuts(text, end);
            boundary.then_some(end)
        })
    })
}

/// `range` of `text` without the whitespace at its ends.
fn trim_range(text: &str, range: std::ops::Range<usize>) -> std::ops::Range<usize> {
    let slice = &text[range.clone()];
    let start = range.start + (slice.len() - slice.trim_start().len());
    let end = range.end - (slice.len() - slice.trim_end().len());
    start..end.max(start)
}

/// The sentences of `display`, in bytes of the collapsed text, trimmed and
/// in order. sentencex runs on the display text, so a paragraph break or
/// a list item ends a sentence even without a mark. A boundary that falls
/// inside a protected span joins the two sentences around it.
fn plan_sentences(
    display: &str,
    collapsed: &Collapsed,
    lang: &str,
    protected: &Protected<'_>,
) -> Vec<std::ops::Range<usize>> {
    let base = display.as_ptr() as usize;
    let mut sentences: Vec<std::ops::Range<usize>> = Vec::new();
    for segment in sentencex::segment(lang, display) {
        let start = segment.as_ptr() as usize - base;
        let range = trim_range(display, start..start + segment.len());
        if range.is_empty() {
            continue;
        }
        let w = collapsed.collapsed_range(range);
        match sentences.last_mut() {
            Some(prev) if protected.splits(prev.end, w.start) => prev.end = w.end,
            _ => sentences.push(w),
        }
    }
    sentences
}

/// The text the chunker cuts (whitespace runs collapsed to one space,
/// trimmed), with the way back to the display text.
struct Collapsed {
    text: String,
    /// For each byte of `text`, the bytes of the display text it stands
    /// for: one byte of the same character, or the whole whitespace run a
    /// space replaced.
    to_display: Vec<std::ops::Range<usize>>,
    /// For each byte of the display text that is not whitespace, its byte
    /// in `text`.
    from_display: Vec<usize>,
}

impl Collapsed {
    fn new(display: &str) -> Self {
        let mut text = String::with_capacity(display.len());
        let mut to_display = Vec::with_capacity(display.len());
        let mut from_display = vec![0usize; display.len() + 1];
        let mut run: Option<usize> = None;
        for (idx, ch) in display.char_indices() {
            if ch.is_whitespace() {
                run.get_or_insert(idx);
                continue;
            }
            if let Some(run_start) = run.take() {
                if !text.is_empty() {
                    text.push(' ');
                    to_display.push(run_start..idx);
                }
            }
            for k in 0..ch.len_utf8() {
                from_display[idx + k] = text.len() + k;
                to_display.push(idx + k..idx + k + 1);
            }
            text.push(ch);
        }
        Self {
            text,
            to_display,
            from_display,
        }
    }

    /// A trimmed range of the display text in the collapsed text.
    fn collapsed_range(&self, range: std::ops::Range<usize>) -> std::ops::Range<usize> {
        let start = self.from_display[range.start];
        let end = self.from_display[range.end - 1] + 1;
        start..end
    }

    /// A non-empty range of the collapsed text in the display text.
    fn display_range(&self, range: std::ops::Range<usize>) -> std::ops::Range<usize> {
        self.to_display[range.start].start..self.to_display[range.end - 1].end
    }

    /// The chunk of `range`, with its place in `display`.
    fn chunk(&self, display: &str, range: std::ops::Range<usize>) -> ChunkText {
        let text = self.text[range.clone()].to_string();
        let shown = self.display_range(range.clone());
        // Each collapsed space whose run was not a single space is an edit
        // from the run (in the display slice) to the space (in the chunk).
        let edits: Vec<Edit> = range
            .clone()
            .filter(|&i| self.text.as_bytes()[i] == b' ')
            .filter(|&i| &display[self.to_display[i].clone()] != " ")
            .map(|i| Edit {
                src: self.to_display[i].start - shown.start..self.to_display[i].end - shown.start,
                dst: i - range.start..i - range.start + 1,
            })
            .collect();
        let to_display =
            OffsetMap::from_edits(shown.len(), text.len(), edits).unwrap_or_else(|e| {
                debug_assert!(false, "chunk map refused: {e}");
                OffsetMap::whole(shown.len(), text.len())
            });
        ChunkText {
            text,
            display: shown,
            to_display,
        }
    }
}

/// The spans of `text` no cut may fall inside, sorted and merged: the
/// dictionary terms of `rules`, the `extra` spans, and dotted tokens
/// (`fazer.ai`, `U.S.A.`, `3.5`, `e.g.`).
pub(super) fn protected_spans(
    text: &str,
    rules: &[crate::pronunciation::PronunciationRule],
    extra: Vec<(usize, usize)>,
) -> Vec<(usize, usize)> {
    let mut spans = crate::pronunciation::match_spans(text, rules);
    spans.extend(
        extra
            .into_iter()
            .filter(|(start, end)| start < end && *end <= text.len()),
    );
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    for window in chars.windows(3) {
        let [(_, before), (idx, '.'), (_, after)] = window else {
            continue;
        };
        if before.is_alphanumeric() && after.is_alphanumeric() {
            spans.push((*idx - before.len_utf8(), *idx + 1 + after.len_utf8()));
        }
    }
    merge_overlapping_spans(spans)
}

#[cfg(test)]
mod plan_tests {
    use super::*;

    fn plan(text: &str, lang: Lang) -> ReadPlan {
        plan_read(text, ChunkOptions::new(lang, true, BUFFERED_CHUNK_LIMITS))
    }

    fn texts(plan: &ReadPlan) -> Vec<&str> {
        plan.chunks.iter().map(|c| c.text.as_str()).collect()
    }

    fn sentences(plan: &ReadPlan) -> Vec<&str> {
        plan.sentences
            .iter()
            .map(|s| &plan.display[s.clone()])
            .collect()
    }

    fn words(text: &str) -> Vec<&str> {
        text.split_whitespace().collect()
    }

    fn dictionary_rule(term: &str) -> crate::pronunciation::PronunciationRule {
        crate::pronunciation::PronunciationRule {
            id: term.into(),
            term: term.into(),
            replacement: "x".into(),
            case_sensitive: false,
            enabled: true,
        }
    }

    /// What every plan must hold: each chunk is the collapsed slice of its
    /// display range and its map says how, the chunks are the collapsed
    /// text in order, each chunk sits inside one sentence (unless short
    /// sentences are joined), and the sentences cover the display text with
    /// only whitespace between them.
    fn assert_plan_holds(plan: &ReadPlan, joined: bool) {
        let d = plan.display.as_str();
        for chunk in &plan.chunks {
            let shown = &d[chunk.display.clone()];
            assert_eq!(normalize_text_whitespace(shown), chunk.text, "{shown:?}");
            assert!(
                chunk.to_display.verify(shown, &chunk.text),
                "map of {:?} does not verify against {shown:?}",
                chunk.text
            );
            // Every byte of the chunk maps back inside its display slice, and
            // the whole chunk maps back to all of it.
            assert_eq!(
                chunk.to_display.map_back(0..chunk.text.len()),
                0..shown.len()
            );
        }
        // The chunks cover the display text in order, with only whitespace
        // left out between them.
        let mut at = 0usize;
        for chunk in &plan.chunks {
            assert!(at <= chunk.display.start, "chunks out of order");
            assert!(
                d[at..chunk.display.start].trim().is_empty(),
                "text left out before {:?}",
                chunk.text
            );
            at = chunk.display.end;
        }
        assert!(
            d[at..].trim().is_empty(),
            "text left out after the last chunk"
        );
        let mut at = 0usize;
        for s in &plan.sentences {
            assert!(s.start < s.end, "empty sentence {s:?}");
            assert!(
                d[at..s.start].trim().is_empty(),
                "gap with text before {s:?}: {:?}",
                &d[at..s.start]
            );
            assert_eq!(d[s.clone()].trim(), &d[s.clone()]);
            at = s.end;
        }
        assert!(d[at..].trim().is_empty(), "text after the last sentence");
        if !joined {
            for chunk in &plan.chunks {
                assert!(
                    plan.sentences
                        .iter()
                        .any(|s| s.start <= chunk.display.start && chunk.display.end <= s.end),
                    "chunk {:?} crosses a sentence",
                    chunk.text
                );
            }
        }
    }

    #[test]
    fn speaks_one_sentence_per_chunk() {
        let p = plan("First sentence. Second sentence? Third!", Lang::EnUs);
        assert_eq!(texts(&p), ["First sentence.", "Second sentence?", "Third!"]);
        assert_eq!(sentences(&p), texts(&p));
        assert_plan_holds(&p, false);
    }

    #[test]
    fn keeps_abbreviations_and_numbers_inside_sentences() {
        let p = plan(
            "Dr. Smith paid $3.50 for it! Then he left at 7 p.m. on Jan. 5.",
            Lang::EnUs,
        );
        assert_eq!(
            texts(&p),
            [
                "Dr. Smith paid $3.50 for it!",
                "Then he left at 7 p.m. on Jan. 5."
            ]
        );
        let p = plan(
            "O Dr. Silva chegou às 14h30. Visite fazer.ai hoje. Em 27/11/2026 o IBGE divulgou 3,5% de alta.",
            Lang::PtBr,
        );
        assert_eq!(
            texts(&p),
            [
                "O Dr. Silva chegou às 14h30.",
                "Visite fazer.ai hoje.",
                "Em 27/11/2026 o IBGE divulgou 3,5% de alta."
            ]
        );
        assert_plan_holds(&p, false);
    }

    #[test]
    fn splits_cjk_and_hindi_sentences() {
        assert_eq!(
            texts(&plan("政府宣布了新的经济措施。明年开始实施！", Lang::Zh)),
            ["政府宣布了新的经济措施。", "明年开始实施！"]
        );
        assert_eq!(
            texts(&plan(
                "今日はいい天気ですね。散歩に行きましょう！どこへ？",
                Lang::Ja
            )),
            ["今日はいい天気ですね。", "散歩に行きましょう！", "どこへ？"]
        );
        let hindi = plan("सरकार ने घोषणा की। यह अच्छा है।", Lang::Hi);
        assert_eq!(texts(&hindi), ["सरकार ने घोषणा की।", "यह अच्छा है।"]);
        assert_plan_holds(&hindi, false);
    }

    #[test]
    fn a_paragraph_break_or_a_list_item_ends_a_sentence() {
        let p = plan(
            "Introdução\n\nO texto começa aqui.\n- item um\n- item dois",
            Lang::PtBr,
        );
        assert_eq!(
            texts(&p),
            [
                "Introdução",
                "O texto começa aqui.",
                "- item um",
                "- item dois"
            ]
        );
        // A single line break inside a sentence does not end it, and the
        // chunk maps it back to the display text.
        let d = "uma linha quebrada\nno meio  da frase continua. Outra.";
        let p = plan(d, Lang::PtBr);
        assert_eq!(
            texts(&p),
            ["uma linha quebrada no meio da frase continua.", "Outra."]
        );
        let first = &p.chunks[0];
        assert_eq!(
            &d[first.display.clone()],
            "uma linha quebrada\nno meio  da frase continua."
        );
        let medo = first.text.find("meio").unwrap();
        // "da" sits one byte later in the display, after the double space.
        let da = first.text.find(" da ").unwrap() + 1;
        assert_eq!(first.to_display.map_back(medo..medo + 4), medo..medo + 4);
        assert_eq!(first.to_display.map_back(da..da + 2), da + 1..da + 3);
        assert_plan_holds(&p, false);
    }

    #[test]
    fn long_first_sentence_splits_at_its_last_clause_within_budget() {
        let text = "I am a computer architect and SoC designer, working across architecture, \
                    systems, and VLSI design for emerging AI workloads.";
        let p = plan(text, Lang::EnUs);
        let chunks = texts(&p);
        assert!(chunks.len() > 1);
        assert!(chunks[0].chars().count() <= FIRST_CHUNK_MAX_CHARS);
        assert!(chunks[0].ends_with(','), "{:?}", chunks[0]);
        assert_eq!(words(&chunks.join(" ")), words(text));
        // The whole sentence is still one sentence.
        assert_eq!(sentences(&p), [text]);
        assert_plan_holds(&p, false);
    }

    /// `:;` wins over a later comma inside the budget.
    #[test]
    fn a_colon_or_semicolon_is_tried_before_a_comma() {
        let text = "Ele trouxe tudo: pão, queijo, presunto, frutas, sucos, café e bolo de milho para a festa.";
        let p = plan(text, Lang::PtBr);
        assert_eq!(texts(&p)[0], "Ele trouxe tudo:");
    }

    #[test]
    fn later_chunks_grow_with_the_text_queued_before_them() {
        let text = format!(
            "Hi there. {}",
            "This clause has some words, and so does this one, ".repeat(8) + "the end."
        );
        let p = plan(&text, Lang::EnUs);
        let mut queued = 0;
        for chunk in texts(&p) {
            let len = chunk.chars().count();
            let budget = queued.clamp(FIRST_CHUNK_MAX_CHARS, BUFFERED_CHUNK_LIMITS.target);
            assert!(len <= budget, "{chunk:?} over {budget}");
            queued += len;
        }
        assert!(p.chunks.len() > 3);
        assert_plan_holds(&p, false);
    }

    /// Without the shortened first chunk the budget is the target from the
    /// start, so a sentence under it stays whole.
    #[test]
    fn without_the_short_start_the_budget_is_the_target() {
        let text = "I am a computer architect and SoC designer, working across architecture, \
                    systems, and VLSI design for emerging AI workloads.";
        let p = plan_read(
            text,
            ChunkOptions::new(Lang::EnUs, false, BUFFERED_CHUNK_LIMITS),
        );
        assert_eq!(
            texts(&p),
            [text.split_whitespace().collect::<Vec<_>>().join(" ")]
        );
    }

    #[test]
    fn does_not_split_inside_numbers_or_times() {
        // Both marks sit inside the first chunk's budget, with no other
        // clause mark before it.
        let text = format!("{}3,5 and 10:30 {}.", "word ".repeat(8), "word ".repeat(15));
        let p = plan(&text, Lang::EnUs);
        // Without a clause boundary the sentence stays whole.
        assert_eq!(p.chunks.len(), 1);
        for chunk in texts(&p) {
            assert!(
                !chunk.ends_with("3,") && !chunk.ends_with("10:"),
                "{chunk:?}"
            );
        }
        assert_plan_holds(&p, false);
    }

    #[test]
    fn splits_cjk_clauses_without_spaces() {
        let text = format!("{}，{}。", "经".repeat(50), "济".repeat(30));
        let p = plan(&text, Lang::Zh);
        assert_eq!(texts(&p)[0], format!("{}，", "经".repeat(50)));
        assert_plan_holds(&p, false);
    }

    /// No clause boundary: a sentence longer than the hard limit is cut at
    /// its last space before it, and no chunk passes the limit in bytes.
    #[test]
    fn a_sentence_without_clauses_is_cut_at_a_space_before_the_hard_limit() {
        let text = format!("{}fim.", "palavra ".repeat(100));
        for shorten in [true, false] {
            let p = plan_read(
                &text,
                ChunkOptions::new(Lang::PtBr, shorten, BUFFERED_CHUNK_LIMITS),
            );
            assert!(p.chunks.len() > 1);
            for chunk in texts(&p) {
                assert!(
                    chunk.len() <= BUFFERED_CHUNK_LIMITS.hard_limit,
                    "{}",
                    chunk.len()
                );
                assert!(chunk.starts_with("palavra") || chunk.starts_with("fim"));
            }
            assert_plan_holds(&p, false);
        }
        // Ideographs without any mark are cut at the hard limit, on a
        // character boundary.
        let text = "天".repeat(400);
        let p = plan(&text, Lang::Zh);
        assert!(p
            .chunks
            .iter()
            .all(|c| c.text.len() <= BUFFERED_CHUNK_LIMITS.hard_limit));
        assert_plan_holds(&p, false);
    }

    /// The hard cut never splits a time with its colon, which is no clause
    /// boundary, and takes the last space before the limit instead.
    #[test]
    fn the_hard_cut_keeps_a_time_whole() {
        let text = format!("{}10:30 {}fim.", "word ".repeat(40), "word ".repeat(40));
        for shorten in [true, false] {
            let p = plan_read(
                &text,
                ChunkOptions::new(Lang::EnUs, shorten, BUFFERED_CHUNK_LIMITS),
            );
            assert!(
                p.chunks.iter().any(|c| c.text.contains("10:30")),
                "{:?}",
                texts(&p)
            );
            assert!(p
                .chunks
                .iter()
                .all(|c| c.text.len() <= BUFFERED_CHUNK_LIMITS.hard_limit));
            assert_plan_holds(&p, false);
        }
    }

    /// With the limit inside a protected span and no space before it, the
    /// cut goes back to just before the span, not past the limit.
    #[test]
    fn the_hard_cut_backs_off_before_a_protected_span() {
        let text = format!("{}3.5{}", "经".repeat(106), "济".repeat(60));
        assert_eq!(text.find('.'), Some(319));
        let p = plan(&text, Lang::Zh);
        assert_eq!(p.chunks[0].text, "经".repeat(106));
        assert!(p.chunks.iter().any(|c| c.text.contains("3.5")));
        assert!(p
            .chunks
            .iter()
            .all(|c| c.text.len() <= BUFFERED_CHUNK_LIMITS.hard_limit));
        assert_plan_holds(&p, false);
    }

    /// Without spaces, the hard cut never lands inside a time, a number or
    /// a dotted token that sits at the limit.
    #[test]
    fn the_hard_cut_keeps_ascii_tokens_whole_without_spaces() {
        for token in ["10:30", "fazer.ai", "3.5", "1,25"] {
            for shift in 0..token.len() {
                let text = format!(
                    "{}{}{token}{}",
                    "经".repeat(106),
                    "x".repeat(shift),
                    "济".repeat(60)
                );
                let p = plan(&text, Lang::Zh);
                assert!(
                    p.chunks.iter().any(|c| c.text.contains(token)),
                    "{token:?} cut at shift {shift}: {:?}",
                    texts(&p)
                );
                assert!(p
                    .chunks
                    .iter()
                    .all(|c| c.text.len() <= BUFFERED_CHUNK_LIMITS.hard_limit));
                assert_plan_holds(&p, false);
            }
        }
    }

    /// A clause cut never falls inside a dictionary term, and a sentence
    /// boundary inside one is dropped.
    #[test]
    fn no_cut_inside_a_dictionary_term() {
        let rules = [
            dictionary_rule("Silva, Souza"),
            dictionary_rule("fazer.ai"),
            dictionary_rule("Ltda. Brasil"),
        ];
        for pad in 0..40 {
            let text = format!(
                "{}Silva, Souza e a fazer.ai assinaram com a Ltda. Brasil, e o resto segue.",
                "a ".repeat(pad)
            );
            let opts = ChunkOptions {
                dictionary: &rules,
                ..ChunkOptions::new(Lang::PtBr, true, BUFFERED_CHUNK_LIMITS)
            };
            let p = plan_read(&text, opts);
            let chunks = texts(&p);
            for term in ["Silva, Souza", "fazer.ai", "Ltda. Brasil"] {
                assert!(
                    chunks.iter().any(|c| c.contains(term)),
                    "{term:?} cut at pad {pad}: {chunks:?}"
                );
            }
            assert!(
                sentences(&p).iter().any(|s| s.contains("Ltda. Brasil")),
                "sentence boundary inside a term at pad {pad}: {:?}",
                sentences(&p)
            );
            assert_plan_holds(&p, false);
        }
    }

    /// In a pt-BR read, a cut never falls inside what the normalizer reads
    /// together, such as an abbreviated date.
    #[test]
    fn no_cut_inside_a_pt_br_protected_span() {
        let rules = crate::text_rules::TextRules::none().normalizing_pt_br(true);
        for pad in 0..40 {
            let text = format!(
                "{}Marcamos para 12 de ago. de 2026, às 14h30, a 12,5 km/h de média, e fim.",
                "a ".repeat(pad)
            );
            let opts = ChunkOptions {
                normalizer_languages: &[Lang::PtBr],
                ..ChunkOptions::new(Lang::PtBr, true, BUFFERED_CHUNK_LIMITS)
            };
            let p = plan_read(&text, opts);
            let chunks = texts(&p);
            for token in ["12 de ago. de 2026", "às 14h30", "12,5 km/h"] {
                assert!(
                    chunks.iter().any(|c| c.contains(token)),
                    "{token:?} cut at pad {pad}: {chunks:?}"
                );
            }
            let read: Vec<String> = chunks
                .iter()
                .map(|c| crate::text_rules::apply_text_rules(c, &rules))
                .collect();
            assert!(
                read.iter()
                    .any(|c| c.contains("doze de agosto de dois mil e vinte e seis")),
                "date read apart at pad {pad}: {read:?}"
            );
            assert_plan_holds(&p, false);
        }
    }

    #[test]
    fn empty_or_whitespace_text_yields_no_chunks() {
        for text in ["", "   \n\t "] {
            let p = plan(text, Lang::EnUs);
            assert!(p.chunks.is_empty());
            assert!(p.sentences.is_empty());
            assert_eq!(p.display, text);
        }
    }

    #[test]
    fn short_sentences_join_only_when_asked() {
        let text = "Oi. Tudo bem? Hoje vamos falar de um assunto bem mais longo do que os anteriores, com calma. Fim.";
        let p = plan(text, Lang::PtBr);
        assert_eq!(p.chunks.len(), 4);
        let opts = ChunkOptions {
            join_short_sentences: true,
            ..ChunkOptions::new(Lang::PtBr, false, STREAMING_CHUNK_LIMITS)
        };
        let joined = plan_read(text, opts);
        assert_eq!(
            texts(&joined),
            [
                "Oi. Tudo bem? Hoje vamos falar de um assunto bem mais longo do que os anteriores, com calma.",
                "Fim."
            ]
        );
        // The sentences stay apart.
        assert_eq!(joined.sentences.len(), 4);
        assert_plan_holds(&joined, true);
        // Never past the streaming target.
        let many = "Curta. ".repeat(200);
        let opts = ChunkOptions {
            join_short_sentences: true,
            ..ChunkOptions::new(Lang::PtBr, false, STREAMING_CHUNK_LIMITS)
        };
        let joined = plan_read(&many, opts);
        assert!(joined.chunks.len() > 1);
        assert!(joined
            .chunks
            .iter()
            .all(|c| c.text.len() <= STREAMING_CHUNK_LIMITS.target));
        assert_plan_holds(&joined, true);
        // Nor past the hard limit of the chosen limits, nor the budget of
        // the shortened start. Accents take two bytes, so the character
        // budget alone would pass the byte limit.
        let many = "Ação é já. ".repeat(200);
        for (limits, shorten) in [
            (BUFFERED_CHUNK_LIMITS, false),
            (BUFFERED_CHUNK_LIMITS, true),
            (STREAMING_CHUNK_LIMITS, true),
        ] {
            let opts = ChunkOptions {
                join_short_sentences: true,
                ..ChunkOptions::new(Lang::PtBr, shorten, limits)
            };
            let joined = plan_read(&many, opts);
            let mut queued = 0usize;
            for chunk in texts(&joined) {
                assert!(chunk.len() <= limits.hard_limit, "{}", chunk.len());
                let len = chunk.chars().count();
                if shorten {
                    let budget = queued.clamp(FIRST_CHUNK_MAX_CHARS, limits.target);
                    assert!(len <= budget, "{len} over {budget}");
                }
                queued += len;
            }
            assert!(joined.chunks[0].text.len() > "Ação é já.".len());
            assert_plan_holds(&joined, true);
        }
    }

    #[test]
    fn maps_languages_to_sentence_rules() {
        assert_eq!(sentence_language(Lang::EnUs), "en");
        assert_eq!(sentence_language(Lang::EnGb), "en");
        assert_eq!(sentence_language(Lang::PtBr), "pt");
        assert_eq!(sentence_language(Lang::Zh), "zh");
        assert_eq!(sentence_language(Lang::Ja), "ja");
        assert_eq!(sentence_language(Lang::Hi), "hi");
    }

    const CORPUS: [(Lang, &str); 8] = [
        (Lang::EnUs, include_str!("../../language/corpus/en.txt")),
        (Lang::Es, include_str!("../../language/corpus/es.txt")),
        (Lang::Fr, include_str!("../../language/corpus/fr.txt")),
        (Lang::Hi, include_str!("../../language/corpus/hi.txt")),
        (Lang::It, include_str!("../../language/corpus/it.txt")),
        (Lang::Ja, include_str!("../../language/corpus/ja.txt")),
        (Lang::PtBr, include_str!("../../language/corpus/pt.txt")),
        (Lang::Zh, include_str!("../../language/corpus/zh.txt")),
    ];

    /// For every text of the corpus, each chunk's display slice maps back
    /// to its text, and the sentences cover the display text: as a whole
    /// file, line by line, as paragraphs, with every option.
    #[test]
    fn every_corpus_text_plans_back_to_its_display_text() {
        let rules = [
            dictionary_rule("fazer.ai"),
            dictionary_rule("Banco Central"),
        ];
        for (lang, corpus) in CORPUS {
            let paragraphs = corpus.replace('\n', "\n\n   ");
            let one_line = corpus.replace('\n', " ");
            let mut inputs: Vec<&str> = corpus.lines().collect();
            inputs.extend([corpus, &paragraphs, &one_line]);
            for text in inputs {
                for shorten in [true, false] {
                    for (limits, join) in [
                        (BUFFERED_CHUNK_LIMITS, false),
                        (STREAMING_CHUNK_LIMITS, false),
                        (STREAMING_CHUNK_LIMITS, true),
                    ] {
                        let opts = ChunkOptions {
                            dictionary: &rules,
                            normalizer_languages: &[Lang::PtBr],
                            join_short_sentences: join,
                            ..ChunkOptions::new(lang, shorten, limits)
                        };
                        let p = plan_read(text, opts);
                        assert_plan_holds(&p, join);
                        assert!(p.chunks.iter().all(|c| c.text.len() <= limits.hard_limit));
                    }
                }
            }
        }
    }
}
