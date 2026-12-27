//! The texts of a recording's chunks, back in one piece.

use crate::script::is_unspaced;

/// Joins chunk texts in order, with a space between two of them unless either side is a script
/// written without spaces. Empty texts are skipped.
#[must_use]
pub fn join_transcripts<S: AsRef<str>>(texts: &[S]) -> String {
    let mut joined = String::new();
    for text in texts {
        let text = text.as_ref().trim();
        if let (Some(last), Some(first)) = (joined.chars().next_back(), text.chars().next())
            && !is_unspaced(last)
            && !is_unspaced(first)
        {
            joined.push(' ');
        }
        joined.push_str(text);
    }
    joined
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spaces_go_only_between_spaced_scripts() {
        for (texts, joined) in [
            (
                [" Olá, tudo bem? ", "", "Tudo certo."],
                "Olá, tudo bem? Tudo certo.",
            ),
            (
                ["今天天气很好。", "我们去公园吧。", ""],
                "今天天气很好。我们去公园吧。",
            ),
            (["I said", "你好", ""], "I said你好"),
            (
                ["안녕하세요.", "반갑습니다.", ""],
                "안녕하세요. 반갑습니다.",
            ),
            // Han outside the first Unicode plane.
            (["你好𠀀", "abc", ""], "你好𠀀abc"),
            (["สวัสดี", "ครับ", ""], "สวัสดีครับ"),
        ] {
            assert_eq!(join_transcripts(&texts), joined);
        }
    }
}
