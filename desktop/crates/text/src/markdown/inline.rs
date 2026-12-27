//! Joining and simplifying pieces of a line.

pub(super) fn append_segment(buffer: &mut String, segment: &str, join: Option<bool>) {
    if segment.is_empty() {
        return;
    }

    if !buffer.is_empty()
        && join.unwrap_or_else(|| {
            needs_space_between(
                buffer.chars().rev().nth(1),
                buffer.chars().next_back(),
                segment.chars().next(),
            )
        })
    {
        buffer.push(' ');
    }
    buffer.push_str(segment);
}

pub(super) fn normalize_inline_whitespace(text: &str) -> String {
    let mut normalized = String::new();
    let mut last_was_space = false;

    for ch in text.chars() {
        if ch.is_whitespace() {
            if !last_was_space {
                normalized.push(' ');
                last_was_space = true;
            }
        } else {
            normalized.push(ch);
            last_was_space = false;
        }
    }

    normalized.trim().to_string()
}

pub(super) fn needs_space_between(
    prev_left: Option<char>,
    left: Option<char>,
    right: Option<char>,
) -> bool {
    match (prev_left, left, right) {
        (_, Some(left), Some(right))
            if left.is_alphanumeric() && matches!(right, '&' | '\'' | '’') =>
        {
            false
        }
        (_, Some('&'), Some(right)) if right.is_alphanumeric() => false,
        (prev_left, Some('\'' | '’' | '‘'), Some(right)) if right.is_alphanumeric() => {
            match prev_left {
                None => false,
                Some(ch)
                    if ch.is_alphanumeric()
                        || ch.is_whitespace()
                        || matches!(ch, '(' | '[' | '{' | '"' | ':' | ';' | '—' | '–') =>
                {
                    false
                }
                Some(_) => true,
            }
        }
        (_, Some(left), Some(right)) => {
            if (left.is_alphanumeric() && matches!(right, '&' | '\'' | '’'))
                || (left == '&' && right.is_alphanumeric())
            {
                false
            } else {
                !left.is_whitespace()
                    && !matches!(right, ',' | '.' | '!' | '?' | ':' | ';' | ')' | ']' | '}')
                    && !matches!(left, '(' | '[' | '{' | '/' | '\n')
            }
        }
        _ => false,
    }
}

pub(super) fn simplify_inline_code(code: &str) -> String {
    let mut simplified = String::new();
    let chars: Vec<char> = code.chars().collect();

    for (index, ch) in chars.iter().enumerate() {
        let prev = index.checked_sub(1).and_then(|idx| chars.get(idx)).copied();
        let next = chars.get(index + 1).copied();
        let adjacent_word_chars = prev.map(is_code_word_char).unwrap_or(false)
            && next.map(is_code_word_char).unwrap_or(false);

        if adjacent_word_chars && matches!(ch, '_' | '-' | '/' | '\\' | '.' | ':') {
            if !simplified.ends_with(' ') {
                simplified.push(' ');
            }
            continue;
        }

        simplified.push(*ch);
    }

    normalize_inline_whitespace(&simplified)
}

fn is_code_word_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric()
}

pub(super) fn simplify_url_for_speech(url: &str) -> String {
    let trimmed = url
        .trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_start_matches("mailto:");

    let mut spoken = String::new();
    let mut previous_was_space = false;

    for ch in trimmed.chars() {
        if ch.is_ascii_alphanumeric() {
            spoken.push(ch);
            previous_was_space = false;
            continue;
        }

        if matches!(
            ch,
            '.' | '/' | '_' | '-' | '?' | '&' | '=' | '#' | ':' | '%'
        ) && !previous_was_space
        {
            spoken.push(' ');
            previous_was_space = true;
        }
    }

    normalize_inline_whitespace(&spoken)
}
