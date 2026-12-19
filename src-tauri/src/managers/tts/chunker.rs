//! Splitting a text into the chunks a read synthesizes one by one, with
//! the spans that must not be cut masked.

use super::*;

/// Soft target for the first chunk, kept small so chunk-1 synthesis finishes
/// quickly and playback starts almost immediately.
pub(super) const FIRST_CHUNK_TARGET_CHARS: usize = 60;

/// Chunk sizes after the ramp: the soft target, the length past which a
/// sentence is split, and how long a join of short sentences may get.
#[derive(Clone, Copy, Debug)]
pub(super) struct ChunkLimits {
    pub(super) target: usize,
    pub(super) hard_limit: usize,
    pub(super) join_soft_limit: usize,
}

/// For engines that return each chunk whole: a chunk must be synthesized
/// before it plays, so chunks stay short.
pub(super) const BUFFERED_CHUNK_LIMITS: ChunkLimits = ChunkLimits {
    target: 260,
    hard_limit: 320,
    join_soft_limit: 380,
};

/// For engines that stream: a chunk starts playing with its first audio, so
/// after the ramp a chunk can hold one or two whole sentences (fewer
/// boundaries, steadier prosody). Kept close to the buffered limits.
pub(super) const STREAMING_CHUNK_LIMITS: ChunkLimits = ChunkLimits {
    target: 360,
    hard_limit: 440,
    join_soft_limit: 480,
};

/// Chunk sizes ramp up: each chunk is at most as long as all the text queued
/// before it, so its synthesis overlaps playback of the earlier chunks instead
/// of starving the player. Jumping straight from a short first chunk to a
/// full-size one causes audible stalls on near-realtime CPUs.
pub(super) fn chunk_target_chars(
    chars_already_chunked: usize,
    shorten_first_chunk: bool,
    limits: ChunkLimits,
) -> usize {
    if !shorten_first_chunk {
        return limits.target;
    }
    if chars_already_chunked == 0 {
        return FIRST_CHUNK_TARGET_CHARS;
    }
    // After a first chunk shorter than the first target (cut at its first
    // pause), the next one stays about as short, down to half the target.
    chars_already_chunked.clamp(FIRST_CHUNK_TARGET_CHARS / 2, limits.target)
}

pub(super) fn chunked_chars(chunks: &[String]) -> usize {
    chunks.iter().map(String::len).sum()
}

/// Pushes `text` as one or more chunks. While the ramp is active, text longer
/// than the current target is split at a natural clause boundary (never
/// mid-word) so early chunks stay small enough to keep playback fed.
pub(super) fn push_ramped_chunk(
    chunks: &mut Vec<String>,
    text: &str,
    shorten_first_chunk: bool,
    limits: ChunkLimits,
) {
    let mut rest = text.trim().to_string();
    loop {
        let target = chunk_target_chars(chunked_chars(chunks), shorten_first_chunk, limits);
        if target >= limits.target || rest.len() <= target {
            break;
        }
        match split_at_clause_boundary(&rest, target) {
            (head, Some(tail)) => {
                chunks.push(head);
                rest = tail;
            }
            (_, None) => break,
        }
    }
    if !rest.is_empty() {
        chunks.push(rest);
    }
}

#[cfg(test)]
pub(super) fn split_text_for_playback(text: &str, shorten_first_chunk: bool) -> Vec<String> {
    split_text_with_limits(text, shorten_first_chunk, BUFFERED_CHUNK_LIMITS, &[], &[])
}

/// Splits `text` into the chunks of a read with `limits`, never inside a
/// term of the pronunciation dictionary (`protected`), a dotted token or,
/// a span a normalizer of `normalizer_languages` reads as one piece.
pub(super) fn split_text_with_limits(
    text: &str,
    shorten_first_chunk: bool,
    limits: ChunkLimits,
    protected: &[crate::pronunciation::PronunciationRule],
    normalizer_languages: &[Lang],
) -> Vec<String> {
    let normalized = normalize_text_whitespace(text);
    if normalized.is_empty() {
        return vec![];
    }
    // The splitters only cut at punctuation and spaces, so those characters
    // are masked inside protected spans and restored in each chunk.
    let extra: Vec<(usize, usize)> = normalizer_languages
        .iter()
        .filter_map(|l| crate::normalizer::for_language(*l))
        .flat_map(|n| n.protected_spans(&normalized))
        .collect();
    let Some((masked, spans)) = mask_protected_spans(&normalized, protected, extra) else {
        return split_with_short_start(&normalized, shorten_first_chunk, limits, &Protected::NONE);
    };
    let guard = Protected {
        text: &masked,
        spans: &spans,
    };
    split_with_short_start(&masked, shorten_first_chunk, limits, &guard)
        .into_iter()
        .map(|chunk| unmask(&chunk))
        .collect()
}

/// [`split_normalized`], with the first chunk ending at the first pause
/// after [`FIRST_PAUSE_MIN_WORDS`] when the first chunk is shortened.
pub(super) fn split_with_short_start(
    text: &str,
    shorten_first_chunk: bool,
    limits: ChunkLimits,
    protected: &Protected<'_>,
) -> Vec<String> {
    let cut = shorten_first_chunk
        .then(|| first_pause_cut(text, limits.hard_limit))
        .flatten();
    let Some(cut) = cut else {
        return split_normalized(text, shorten_first_chunk, limits, protected, Vec::new());
    };
    split_normalized(
        text[cut..].trim_start(),
        shorten_first_chunk,
        limits,
        protected,
        vec![text[..cut].trim().to_string()],
    )
}

/// The first chunk is synthesized whole before the first sound, so it ends
/// at the first pause (a sentence or clause mark) once about this many
/// words are behind it.
pub(super) const FIRST_PAUSE_MIN_WORDS: usize = 6;

/// Past this many characters without such a pause, the first chunk falls
/// back to the size target ([`FIRST_CHUNK_TARGET_CHARS`]).
pub(super) const FIRST_PAUSE_MAX_CHARS: usize = 120;

/// Where the first chunk ends: just past the first pause with at least
/// [`FIRST_PAUSE_MIN_WORDS`] words before it. Words are counted the way
/// they are spoken, in half words: a word is two halves, and each digit
/// adds one, since a number is read as several words in any language
/// ("2026" is four or more). Japanese and Chinese have no spaces, so each
/// of their characters is one half. `None` when there is no such pause in
/// the first [`FIRST_PAUSE_MAX_CHARS`] characters (and `max_bytes`
/// bytes), or nothing after it. A pause inside brackets does not count,
/// and the closing bracket does. Closing quotes right after the pause stay
/// with it.
pub(super) fn first_pause_cut(text: &str, max_bytes: usize) -> Option<usize> {
    let mut halves = 0usize;
    let mut in_word = false;
    let mut depth = 0usize;
    for (chars, (idx, ch)) in text.char_indices().enumerate() {
        if chars >= FIRST_PAUSE_MAX_CHARS {
            return None;
        }
        if ch.is_whitespace() {
            in_word = false;
            continue;
        }
        if is_spaceless_script(ch) {
            halves += 1;
            in_word = false;
        } else if !in_word {
            halves += 2;
            in_word = true;
        }
        if ch.is_ascii_digit() {
            halves += 1;
        }
        // No pause inside brackets: the closing one is the pause.
        let closes = matches!(ch, ')' | ']' | '）') && depth > 0;
        match ch {
            '(' | '[' | '（' => depth += 1,
            ')' | ']' | '）' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if halves < FIRST_PAUSE_MIN_WORDS * 2 {
            continue;
        }
        let pause = (closes && depth == 0)
            || (depth == 0 && (is_sentence_boundary_char(ch) || is_clause_boundary_char(ch)));
        let ch_len = ch.len_utf8();
        if !pause || is_punctuation_between_ascii_digits(text, idx, ch_len) {
            continue;
        }
        let end = past_closers(text, idx + ch_len);
        let next = text[end..].chars().next();
        let ends_here = ch_len > 1 || next.is_none_or(|c| c.is_whitespace());
        if !ends_here {
            continue;
        }
        if end > max_bytes {
            return None;
        }
        return (!text[end..].trim().is_empty()).then_some(end);
    }
    None
}

/// `idx` moved past the closing quotes and brackets that start at it.
pub(super) fn past_closers(text: &str, idx: usize) -> usize {
    let rest = &text[idx..];
    let closers = rest
        .char_indices()
        .find(|(_, c)| !matches!(c, '"' | '\'' | '”' | '’' | '»' | '」' | '』' | '）' | '】'))
        .map_or(rest.len(), |(i, _)| i);
    idx + closers
}

/// Characters of scripts written without spaces between words: CJK
/// ideographs, kana and the full-width marks.
pub(super) fn is_spaceless_script(ch: char) -> bool {
    matches!(ch as u32,
        0x3000..=0x30FF // CJK marks, hiragana, katakana
        | 0x3400..=0x4DBF // CJK extension A
        | 0x4E00..=0x9FFF // CJK ideographs
        | 0xFF00..=0xFFEF // full-width forms
    )
}

/// Stand-ins for the characters a splitter may cut at, from the Unicode
/// private use area. Same order as [`MASK_TARGETS`].
pub(super) const MASK_BASE: u32 = 0xE000;
pub(super) const MASK_TARGETS: [char; 19] = [
    '.', ',', ';', ':', '!', '?', '…', ')', ']', ' ', '-', '。', '！', '？', '、', '，', '；',
    '：', '।',
];

/// `text` with the cut points inside protected spans replaced by stand-ins:
/// the terms of the dictionary rules, the `extra` spans, and the inner dots of dotted tokens
/// (`fazer.ai`, `U.S.A.`, `3.5`, `e.g.`). `None` when there is nothing to
/// protect, or when the text already holds a stand-in character.
pub(super) fn mask_protected_spans(
    text: &str,
    rules: &[crate::pronunciation::PronunciationRule],
    extra: Vec<(usize, usize)>,
) -> Option<(String, Vec<(usize, usize)>)> {
    if text.chars().any(|c| unmask_char(c) != c) {
        return None;
    }
    let mut protect = vec![false; text.len()];
    // Whole spans no cut may fall inside, in `text`'s offsets: dictionary
    // terms and, in a pt-BR read, what the normalizer reads together.
    let mut spans = crate::pronunciation::match_spans(text, rules);
    spans.extend(
        extra
            .into_iter()
            .filter(|(start, end)| start < end && *end <= text.len()),
    );
    for (start, end) in &spans {
        protect[*start..*end].iter_mut().for_each(|p| *p = true);
    }
    // A dot between two letters or digits is part of a token, never the
    // end of a sentence.
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    for window in chars.windows(3) {
        let [(_, before), (idx, '.'), (_, after)] = window else {
            continue;
        };
        if before.is_alphanumeric() && after.is_alphanumeric() {
            protect[*idx] = true;
            spans.push((*idx - before.len_utf8(), *idx + 1 + after.len_utf8()));
        }
    }
    if spans.is_empty() {
        return None;
    }
    // Offsets move: a stand-in takes three bytes where '.' took one.
    let mut masked = String::with_capacity(text.len() + 8);
    let mut offset = vec![0usize; text.len() + 1];
    for (idx, ch) in text.char_indices() {
        offset[idx] = masked.len();
        match MASK_TARGETS.iter().position(|t| *t == ch) {
            Some(slot) if protect[idx] => {
                masked.push(char::from_u32(MASK_BASE + slot as u32).unwrap_or(ch))
            }
            _ => masked.push(ch),
        }
    }
    offset[text.len()] = masked.len();
    let spans = merge_overlapping_spans(spans)
        .into_iter()
        .map(|(start, end)| (offset[start], offset[end]))
        .collect();
    Some((masked, spans))
}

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
    const NONE: Protected<'static> = Protected {
        text: "",
        spans: &[],
    };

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

    /// `idx` moved to the end of the protected span it falls inside.
    fn past(&self, slice: &str, idx: usize) -> usize {
        let Some(base) = self.base(slice) else {
            return idx;
        };
        self.containing(base + idx)
            .map_or(idx, |(_, end)| (end - base).min(slice.len()))
    }
}

pub(super) fn unmask_char(ch: char) -> char {
    let code = ch as u32;
    if (MASK_BASE..MASK_BASE + MASK_TARGETS.len() as u32).contains(&code) {
        MASK_TARGETS[(code - MASK_BASE) as usize]
    } else {
        ch
    }
}

pub(super) fn unmask(text: &str) -> String {
    text.chars().map(unmask_char).collect()
}

/// Splits `normalized` into chunks, after the chunks already cut from the
/// text before it (`chunks`), which the ramp counts as queued.
pub(super) fn split_normalized(
    normalized: &str,
    shorten_first_chunk: bool,
    limits: ChunkLimits,
    protected: &Protected<'_>,
    mut chunks: Vec<String>,
) -> Vec<String> {
    let sentences = split_into_sentences(normalized);
    let mut current_chunk = String::new();

    for sentence in sentences {
        let sentence_parts =
            split_long_segment(sentence, limits.target, limits.hard_limit, protected);

        for part in sentence_parts {
            if current_chunk.is_empty() {
                current_chunk.push_str(part);
                continue;
            }

            let current_target =
                chunk_target_chars(chunked_chars(&chunks), shorten_first_chunk, limits);

            let candidate_len = current_chunk.len() + 1 + part.len();
            if candidate_len <= current_target
                || (candidate_len <= limits.join_soft_limit
                    && current_chunk.len() < current_target / 2)
            {
                current_chunk.push(' ');
                current_chunk.push_str(part);
                continue;
            }

            push_ramped_chunk(&mut chunks, &current_chunk, shorten_first_chunk, limits);
            current_chunk.clear();
            current_chunk.push_str(part);
        }
    }

    push_ramped_chunk(&mut chunks, &current_chunk, shorten_first_chunk, limits);

    if chunks.is_empty() {
        vec![normalized.to_string()]
    } else {
        chunks
    }
}

/// Split text at the best natural boundary near `target` chars.
///
/// Scans the window `[target/2 .. target*2]` for sentence-ending punctuation
/// (`.!?`), clause boundaries (`,;:`), and closing brackets/parens (`)]`).
/// Among all candidates the one closest to `target` wins — this keeps the
/// first chunk near the ideal size without favouring an awkward split just
/// because it is a comma rather than a closing paren.
///
/// If no natural boundary is found, returns the whole text unsplit — a longer
/// first chunk is preferable to a jarring mid-word break.
pub(super) fn split_at_clause_boundary(text: &str, target: usize) -> (String, Option<String>) {
    let search_limit = (target * 2).min(text.len());
    let min_pos = target / 2;

    // (position, effective_distance) — lower distance wins.
    // Sentence-end and closing-bracket boundaries get a bonus (reduced
    // effective distance) so that a slightly farther `.` or `)` is preferred
    // over a nearby `,` when both are close to `target`.  This avoids
    // splitting inside parentheticals or between "August 19," and "1946)".
    const STRONG_BOUNDARY_BONUS: usize = 10;
    let mut best: Option<(usize, usize)> = None; // (pos, effective_distance)

    for (idx, ch) in text.char_indices() {
        let pos = idx + ch.len_utf8();
        if pos < min_pos {
            continue;
        }
        if idx > search_limit {
            break;
        }

        let ch_len = ch.len_utf8();
        if is_punctuation_between_ascii_digits(text, idx, ch_len) {
            continue;
        }

        let is_strong = is_sentence_boundary_char(ch) || matches!(ch, ')' | ']');
        let is_weak = is_clause_boundary_char(ch);

        if is_strong || is_weak {
            let raw_dist = pos.abs_diff(target);
            let eff_dist = if is_strong {
                raw_dist.saturating_sub(STRONG_BOUNDARY_BONUS)
            } else {
                raw_dist
            };
            if best.is_none() || eff_dist < best.unwrap().1 {
                best = Some((pos, eff_dist));
            }
        }
    }

    match best {
        Some((pos, _)) if pos < text.len() => {
            let head = text[..pos].trim().to_string();
            let tail = text[pos..].trim().to_string();
            if tail.is_empty() {
                (head, None)
            } else {
                (head, Some(tail))
            }
        }
        _ => {
            // No good boundary found — keep the text whole rather than
            // introducing a mid-word break.
            (text.trim().to_string(), None)
        }
    }
}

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

pub(super) fn split_into_sentences(text: &str) -> Vec<&str> {
    let mut sentences = Vec::new();
    let mut start = 0usize;
    let bytes = text.as_bytes();

    for (idx, ch) in text.char_indices() {
        if !is_sentence_boundary_char(ch) {
            continue;
        }

        let ch_len = ch.len_utf8();
        if is_punctuation_between_ascii_digits(text, idx, ch_len) {
            continue;
        }

        let next_idx = if is_spaceless_sentence_end(ch) {
            past_closers(text, idx + ch_len)
        } else {
            idx + ch_len
        };
        let next_is_boundary = next_idx >= bytes.len()
            || is_spaceless_sentence_end(ch)
            || bytes[next_idx].is_ascii_whitespace()
            || matches!(bytes[next_idx], b'"' | b'\'' | b')' | b']');
        if !next_is_boundary {
            continue;
        }

        let segment = text[start..next_idx].trim();
        if !segment.is_empty() {
            sentences.push(segment);
        }
        start = next_idx;
    }

    if start < text.len() {
        let trailing = text[start..].trim();
        if !trailing.is_empty() {
            sentences.push(trailing);
        }
    }

    if sentences.is_empty() {
        vec![text]
    } else {
        sentences
    }
}

pub(super) fn split_long_segment<'t>(
    segment: &'t str,
    target: usize,
    hard_limit: usize,
    protected: &Protected<'_>,
) -> Vec<&'t str> {
    if segment.len() <= hard_limit {
        return vec![segment];
    }

    let mut parts = Vec::new();
    let mut offset = 0usize;
    while offset < segment.len() {
        let remaining = &segment[offset..];
        if remaining.len() <= hard_limit {
            parts.push(remaining.trim());
            break;
        }

        let boundary = find_split_index_guarded(remaining, target, hard_limit, protected);
        let piece = remaining[..boundary].trim();
        if !piece.is_empty() {
            parts.push(piece);
        }
        offset += boundary;
    }

    parts
}

#[cfg(test)]
pub(super) fn find_split_index(text: &str, target: usize, hard_limit: usize) -> usize {
    find_split_index_guarded(text, target, hard_limit, &Protected::NONE)
}

/// Where to cut a long segment: the last sentence end, clause end or space
/// before `hard_limit` (from `target / 2` on), else the hard limit itself.
/// No cut falls inside a protected span: candidates inside one are skipped
/// and the hard cut moves to its end.
pub(super) fn find_split_index_guarded(
    text: &str,
    target: usize,
    hard_limit: usize,
    protected: &Protected<'_>,
) -> usize {
    let mut last_sentence = None;
    let mut last_clause = None;
    let mut last_space = None;

    for (idx, ch) in text.char_indices() {
        if idx > hard_limit {
            break;
        }
        let ch_len = ch.len_utf8();
        if protected.cuts(text, idx) || protected.cuts(text, idx + ch_len) {
            continue;
        }
        let is_numeric_punctuation = is_punctuation_between_ascii_digits(text, idx, ch_len);
        if ch.is_whitespace() {
            last_space = Some(idx);
        }
        if is_sentence_boundary_char(ch) {
            if !is_numeric_punctuation {
                last_sentence = Some(idx + ch_len);
            }
        } else if is_clause_boundary_char(ch) && !is_numeric_punctuation {
            last_clause = Some(idx + ch_len);
        }
    }

    if let Some(idx) = last_sentence.filter(|idx| *idx >= target / 2 && *idx <= hard_limit) {
        return idx;
    }
    if let Some(idx) = last_clause.filter(|idx| *idx >= target / 2 && *idx <= hard_limit) {
        return idx;
    }
    if let Some(idx) = last_space.filter(|idx| *idx >= target / 2 && *idx <= hard_limit) {
        return idx;
    }

    let fallback = text
        .char_indices()
        .find(|(idx, _)| *idx >= hard_limit)
        .map(|(idx, _)| idx)
        .unwrap_or(text.len());

    let fallback = protected.past(text, fallback);
    adjust_split_index_for_numeric_connector(text, fallback)
}

/// Sentence ends: Latin marks, the full-width marks of Japanese and
/// Chinese, and the danda of Hindi and other Indic scripts.
pub(super) fn is_sentence_boundary_char(ch: char) -> bool {
    matches!(ch, '.' | '!' | '?' | '…') || is_spaceless_sentence_end(ch)
}

/// Sentence ends that need no space after them.
pub(super) fn is_spaceless_sentence_end(ch: char) -> bool {
    matches!(ch, '。' | '！' | '？' | '।')
}

pub(super) fn is_clause_boundary_char(ch: char) -> bool {
    matches!(ch, ',' | ';' | ':' | '、' | '，' | '；' | '：')
}

pub(super) fn is_punctuation_between_ascii_digits(text: &str, idx: usize, ch_len: usize) -> bool {
    let ch = text[idx..idx + ch_len].chars().next();
    if !matches!(ch, Some('.' | ',')) {
        return false;
    }

    let prev = text[..idx].chars().next_back();
    let next = text[idx + ch_len..].chars().next();

    matches!(
        (prev, next),
        (Some(left), Some(right)) if left.is_ascii_digit() && right.is_ascii_digit()
    )
}

pub(super) fn adjust_split_index_for_numeric_connector(text: &str, idx: usize) -> usize {
    if idx == 0 || idx >= text.len() || !split_breaks_numeric_connector(text, idx) {
        return idx;
    }

    let mut forward = idx;
    while forward < text.len() && split_breaks_numeric_connector(text, forward) {
        let Some(next_ch) = text[forward..].chars().next() else {
            break;
        };
        forward += next_ch.len_utf8();
    }
    if !split_breaks_numeric_connector(text, forward) {
        return forward;
    }

    let mut backward = idx;
    while backward > 0 && split_breaks_numeric_connector(text, backward) {
        let Some((prev_idx, _)) = text[..backward].char_indices().next_back() else {
            break;
        };
        backward = prev_idx;
    }
    backward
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
