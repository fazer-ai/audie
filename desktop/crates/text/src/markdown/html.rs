//! The text of an HTML fragment.

use super::inline::normalize_inline_whitespace;

pub(super) fn strip_html_tags(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    let mut entity = String::new();
    let mut in_entity = false;

    for ch in html.chars() {
        if in_entity {
            if ch == ';' {
                if let Some(decoded) = decode_html_entity(&entity) {
                    out.push_str(&decoded);
                } else {
                    out.push('&');
                    out.push_str(&entity);
                    out.push(';');
                }
                entity.clear();
                in_entity = false;
                continue;
            }

            if entity.len() < 16 {
                entity.push(ch);
            }
            continue;
        }

        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            '&' if !in_tag => {
                in_entity = true;
                entity.clear();
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }

    if in_entity {
        out.push('&');
        out.push_str(&entity);
    }

    normalize_inline_whitespace(&out)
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
