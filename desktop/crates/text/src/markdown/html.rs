//! The text of an HTML fragment.

use super::inline::normalize_inline_whitespace;

/// No entity decoded here is longer.
const LONGEST_ENTITY: usize = 16;

pub(super) fn strip_html_tags(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    let mut rest = html;
    while let Some(ch) = rest.chars().next() {
        rest = &rest[ch.len_utf8()..];
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if in_tag => {}
            '&' => match entity(rest) {
                Some((decoded, after)) => {
                    out.push_str(&decoded);
                    rest = after;
                }
                // An ampersand of the text ("Smith & Sons").
                None => out.push('&'),
            },
            _ => out.push(ch),
        }
    }
    normalize_inline_whitespace(&out)
}

/// What the entity after an ampersand stands for, and the text after it.
fn entity(text: &str) -> Option<(String, &str)> {
    let end = text
        .bytes()
        .take(LONGEST_ENTITY + 1)
        .position(|byte| byte == b';')?;
    let decoded = decode_html_entity(text.get(..end)?)?;
    Some((decoded, text.get(end + 1..)?))
}

fn decode_html_entity(entity: &str) -> Option<String> {
    match entity {
        "amp" => Some("&".to_string()),
        "lt" => Some("<".to_string()),
        "gt" => Some(">".to_string()),
        "quot" => Some("\"".to_string()),
        "apos" => Some("'".to_string()),
        "nbsp" => Some(" ".to_string()),
        _ => decode_numeric_html_entity(entity),
    }
}

fn decode_numeric_html_entity(entity: &str) -> Option<String> {
    let code = entity.strip_prefix('#')?;

    let (radix, digits) = match code.as_bytes() {
        [b'x', rest @ ..] | [b'X', rest @ ..] => (16, std::str::from_utf8(rest).ok()?),
        _ => (10, code),
    };

    if digits.is_empty() {
        return None;
    }

    let value = u32::from_str_radix(digits, radix).ok()?;
    char::from_u32(value).map(|decoded| decoded.to_string())
}
