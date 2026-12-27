//! Where the sentences of a text and the passages inside them are.

use std::ops::Range;

/// Characters that end a sentence.
pub(super) fn ends_sentence(c: char) -> bool {
    matches!(c, '.' | '?' | '!' | '…' | '\n' | '。' | '！' | '？' | '।')
}

/// Sentence ends that need no space after them.
fn ends_without_space(c: char) -> bool {
    matches!(c, '\n' | '。' | '！' | '？' | '।')
}

/// Characters that bound a clause or an enclosed passage.
fn bounds_clause(c: char) -> bool {
    matches!(
        c,
        ',' | ';'
            | ':'
            | '—'
            | '–'
            | '('
            | ')'
            | '['
            | ']'
            | '"'
            | '“'
            | '”'
            | '«'
            | '»'
            | '、'
            | '，'
            | '；'
            | '：'
            | '（'
            | '）'
            | '「'
            | '」'
            | '『'
            | '』'
    )
}

/// Closing marks a sentence end takes with it.
fn closes(c: char) -> bool {
    matches!(c, '"' | '”' | ')' | '»' | '）' | '」' | '』')
}

/// Byte ranges of the sentences of `text`: each ends after its final marks
/// and the whitespace that follows them.
pub(super) fn sentence_ranges(text: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if !ends_sentence(c) {
            continue;
        }
        // Take the rest of the marks and closing quotes, then the spaces.
        let mut end = i + c.len_utf8();
        let mut spaceless_end = ends_without_space(c);
        while let Some(&(j, d)) = chars.peek() {
            if ends_sentence(d) || closes(d) {
                spaceless_end |= ends_without_space(d);
                end = j + d.len_utf8();
                chars.next();
            } else {
                break;
            }
        }
        match chars.peek() {
            // "2.0", "fazer.ai": a Latin mark needs a space after it.
            Some(&(_, d)) if !d.is_whitespace() && !spaceless_end => continue,
            _ => {}
        }
        while let Some(&(j, d)) = chars.peek() {
            if d.is_whitespace() {
                end = j + d.len_utf8();
                chars.next();
            } else {
                break;
            }
        }
        ranges.push(start..end);
        start = end;
    }
    if start < text.len() {
        ranges.push(start..text.len());
    }
    ranges
}

/// Byte ranges of the clauses of a sentence, between clause bounds (the
/// bounds themselves belong to no clause).
pub(super) fn clause_ranges(sentence: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut start = 0;
    for (i, c) in sentence.char_indices() {
        // A separator inside a number ("10:30", "1,5") bounds nothing.
        let in_number = matches!(c, ',' | ':')
            && sentence[..i]
                .chars()
                .next_back()
                .is_some_and(|p| p.is_ascii_digit())
            && sentence[i + c.len_utf8()..]
                .chars()
                .next()
                .is_some_and(|n| n.is_ascii_digit());
        if bounds_clause(c) && !in_number {
            if start < i {
                ranges.push(start..i);
            }
            start = i + c.len_utf8();
        }
    }
    if start < sentence.len() {
        ranges.push(start..sentence.len());
    }
    ranges
}

/// Byte ranges of the passages inside parentheses or quotes in a sentence,
/// without the enclosing marks.
pub(super) fn enclosed_ranges(sentence: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut open: Option<(char, usize)> = None;
    for (i, c) in sentence.char_indices() {
        match open {
            None => {
                if matches!(c, '(' | '[' | '"' | '“' | '«' | '（' | '「' | '『') {
                    open = Some((c, i + c.len_utf8()));
                }
            }
            Some((o, start)) => {
                let closes = matches!(
                    (o, c),
                    ('(', ')')
                        | ('[', ']')
                        | ('"', '"')
                        | ('“', '”')
                        | ('«', '»')
                        | ('（', '）')
                        | ('「', '」')
                        | ('『', '』')
                );
                if closes {
                    ranges.push(start..i);
                    open = None;
                }
            }
        }
    }
    ranges
}
