//! Planning a text into the chunks a read synthesizes one by one: one
//! sentence per chunk, never cut inside a span read as one piece.

mod collapsed;
mod cuts;
mod sentences;
#[cfg(test)]
mod tests;

use std::ops::Range;

use audie_timeline::ReadPlan;

use crate::speech::SpeechRules;
use collapsed::Collapsed;
use cuts::Cutter;

/// Chunk sizes after the ramp.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChunkLimits {
    /// Characters a sentence is cut to at its clauses.
    pub target: usize,
    /// Bytes no chunk passes, unless a single protected span does.
    pub hard_limit: usize,
}

impl ChunkLimits {
    /// For engines that return each chunk whole: a chunk must be synthesized
    /// before it plays, so chunks stay short.
    pub const BUFFERED: Self = Self {
        target: 260,
        hard_limit: 320,
    };

    /// For engines that stream: a chunk starts playing with its first audio, so
    /// a longer sentence can stay whole. Kept close to the buffered limits.
    pub const STREAMING: Self = Self {
        target: 360,
        hard_limit: 440,
    };
}

/// Longest first chunk of a planned read, in characters. Later chunks may
/// be as long as all the text queued before them (see [`plan_read`]).
const FIRST_CHUNK_MAX_CHARS: usize = 60;

/// With [`ChunkOptions::join_short_sentences`], a sentence shorter than
/// this many characters is joined to the next one.
const SHORT_SENTENCE_CHARS: usize = 40;

/// How [`plan_read`] cuts a text.
#[derive(Clone, Copy, Debug)]
pub struct ChunkOptions {
    pub limits: ChunkLimits,
    /// The first chunk has at most 60 characters and the budget grows with the
    /// queued text, so the first audio comes sooner.
    pub shorten_first_chunk: bool,
    /// For third party OpenAI-compatible engines: a sentence shorter than 40
    /// characters is joined to the next one, up to the streaming target.
    pub join_short_sentences: bool,
}

impl ChunkOptions {
    /// One sentence per chunk, with a short first chunk.
    pub fn new(limits: ChunkLimits) -> Self {
        Self {
            limits,
            shorten_first_chunk: true,
            join_short_sentences: false,
        }
    }

    /// The most characters the next chunk may hold, with `queued` characters
    /// already in chunks before it.
    fn budget(&self, queued: usize) -> usize {
        if self.shorten_first_chunk {
            queued.clamp(
                FIRST_CHUNK_MAX_CHARS,
                self.limits.target.max(FIRST_CHUNK_MAX_CHARS),
            )
        } else {
            self.limits.target
        }
    }
}

/// Plans the read of `display` (the display text): one chunk per sentence,
/// with a sentence longer than the budget cut at its last clause boundary
/// inside the budget. Each chunk is a slice of the whitespace-collapsed
/// text, with its place in `display`.
///
/// The budget is 60 characters for the first chunk and then the characters
/// already queued, up to `limits.target`, so synthesis of a chunk overlaps
/// playback of the ones before it. Without `shorten_first_chunk` it is
/// `limits.target` from the start. No chunk is longer than
/// `limits.hard_limit` bytes: without a clause boundary, a longer sentence is
/// cut at its last space before the limit.
///
/// `rules` are the ones the chunks will be prepared with. Their main language
/// picks the sentence rules, and no sentence boundary and no cut falls inside
/// what they read as one piece: a dictionary term, what a normalizer reads
/// together, a dotted token.
pub fn plan_read(display: &str, rules: &SpeechRules, options: &ChunkOptions) -> ReadPlan {
    let collapsed = Collapsed::new(display);
    let text = collapsed.text();
    let cutter = Cutter::new(text, rules);
    let sentences = sentences::plan(display, &collapsed, rules.languages.primary, &cutter);

    let mut pieces: Vec<Piece> = Vec::new();
    let mut queued = 0usize;
    for sentence in &sentences {
        let first_piece = pieces.len();
        let mut rest = sentence.clone();
        while !rest.is_empty() {
            let end =
                row_end(display, &collapsed, rest.clone(), options.limits).unwrap_or_else(|| {
                    cutter.piece_end(rest.clone(), options.budget(queued), options.limits)
                });
            let piece = trim_range(text, rest.start..end);
            if !piece.is_empty() {
                queued += text[piece.clone()].chars().count();
                pieces.push(Piece {
                    range: piece,
                    whole_sentence: false,
                });
            }
            rest = trim_range(text, end..rest.end);
        }
        if let [only] = &mut pieces[first_piece..] {
            only.whole_sentence = true;
        }
    }
    if options.join_short_sentences {
        pieces = join_short(text, pieces, options);
    }

    ReadPlan {
        display: display.to_string(),
        chunks: pieces
            .into_iter()
            .map(|piece| collapsed.chunk(display, piece.range))
            .collect(),
        sentences: sentences
            .into_iter()
            .map(|sentence| collapsed.display_range(sentence))
            .collect(),
    }
}

/// Where the next chunk of a table ends (see `markdown::table`): after as many whole rows as the hard
/// limit has room for, whatever the budget. The numbers of a row mean little without the names of the
/// columns, which are in the first. `None` out of a table, and for a row too long.
fn row_end(
    display: &str,
    collapsed: &Collapsed,
    rest: Range<usize>,
    limits: ChunkLimits,
) -> Option<usize> {
    let text = collapsed.text();
    let is_row_end = |at: usize| {
        text[..at].ends_with(';') && display[collapsed.display_range(at..at + 1)].contains('\n')
    };
    let limit = rest.end.min(rest.start + limits.hard_limit);
    let mut ends = text[rest.clone()]
        .match_indices(' ')
        .map(|(space, _)| rest.start + space)
        .filter(|&at| is_row_end(at));
    let first = ends.next()?;
    if rest.end <= limit {
        return Some(rest.end);
    }
    let last = ends.take_while(|&at| at <= limit).last().unwrap_or(first);
    (last <= limit).then_some(last)
}

/// A chunk being planned: bytes of the collapsed text.
struct Piece {
    range: Range<usize>,
    /// The piece is a whole sentence (the sentence was not cut).
    whole_sentence: bool,
}

/// Joins each whole sentence shorter than [`SHORT_SENTENCE_CHARS`] to the
/// whole sentence after it, while the result fits in the streaming target,
/// the hard limit and the budget of the chunk.
fn join_short(text: &str, pieces: Vec<Piece>, options: &ChunkOptions) -> Vec<Piece> {
    let max_bytes = ChunkLimits::STREAMING.target.min(options.limits.hard_limit);
    let mut joined: Vec<Piece> = Vec::with_capacity(pieces.len());
    // Characters in the chunks before the one being joined.
    let mut queued = 0usize;
    // The length of the last sentence of the chunk being joined.
    let mut last_sentence_chars = usize::MAX;
    for piece in pieces {
        let chars = text[piece.range.clone()].chars().count();
        if let Some(prev) = joined.last_mut() {
            let candidate = &text[prev.range.start..piece.range.end];
            let fits =
                candidate.len() <= max_bytes && candidate.chars().count() <= options.budget(queued);
            if prev.whole_sentence
                && piece.whole_sentence
                && last_sentence_chars < SHORT_SENTENCE_CHARS
                && fits
            {
                prev.range.end = piece.range.end;
                last_sentence_chars = chars;
                continue;
            }
            queued += text[prev.range.clone()].chars().count();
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

/// `range` of `text` without the whitespace at its ends.
fn trim_range(text: &str, range: Range<usize>) -> Range<usize> {
    let slice = &text[range.clone()];
    let start = range.end - slice.trim_start().len();
    let end = range.start + slice.trim_end().len();
    start..end.max(start)
}
