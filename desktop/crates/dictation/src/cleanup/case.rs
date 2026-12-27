//! Letter case.

/// `text` with its first letter or digit in upper case.
pub(crate) fn capitalize_first(text: &str) -> String {
    let Some((index, first)) = text.char_indices().find(|(_, c)| c.is_alphanumeric()) else {
        return text.to_owned();
    };
    let mut capitalized = String::with_capacity(text.len());
    capitalized.push_str(&text[..index]);
    capitalized.extend(first.to_uppercase());
    capitalized.push_str(&text[index + first.len_utf8()..]);
    capitalized
}
