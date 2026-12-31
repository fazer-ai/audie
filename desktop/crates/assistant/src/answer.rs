//! What a model answers, without what it puts around it.

/// The text between the tags the instructions ask for. The last one, because a model that changes
/// its mind says it again. A model that forgets the tags has answered with the text alone, and may
/// have copied the ones of the question, named `asked`.
pub(crate) fn result(answer: &str, asked: &str) -> String {
    let answer = strip_reasoning(answer);
    let inside = answer.rsplit_once("<result>").map(|(_, rest)| rest);
    let text = inside.unwrap_or(&answer);
    let text = text.split_once("</result>").map_or(text, |(text, _)| text);
    let text = strip_code_fence(text.trim()).trim();
    let text = text.strip_prefix(&format!("<{asked}>")).unwrap_or(text);
    let text = text.strip_suffix(&format!("</{asked}>")).unwrap_or(text);
    text.trim().to_owned()
}

/// Drops `<think>...</think>` blocks that reasoning models emit before the answer.
fn strip_reasoning(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("<think>") {
        out.push_str(&rest[..start]);
        match rest[start..].find("</think>") {
            Some(end) => rest = &rest[start + end + "</think>".len()..],
            // Unclosed block: everything after it is reasoning.
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

/// Unwraps output fenced as a code block (```text ... ```).
fn strip_code_fence(text: &str) -> &str {
    let Some(inner) = text.strip_prefix("```") else {
        return text;
    };
    let Some(inner) = inner.strip_suffix("```") else {
        return text;
    };
    // Skip an optional language tag on the opening line.
    match inner.find('\n') {
        Some(newline) if !inner[..newline].contains(' ') => &inner[newline + 1..],
        _ => inner,
    }
}

#[cfg(test)]
mod tests {
    use super::result;

    #[test]
    fn only_the_text_asked_for_is_left() {
        for answer in [
            "Bom dia.",
            "<result>Bom dia.</result>",
            "<result>\nBom dia.\n</result>\n\nWait, the transcript is in Portuguese.",
            "Aplicando as regras: <result>bom dia</result> Falta o ponto. <result>Bom dia.</result>",
            "<result>Bom dia.",
            "<think><result>não</result></think><result>Bom dia.</result>",
            "```\n<result>Bom dia.</result>\n```",
            "<result>```\nBom dia.\n```</result>",
            "<passage>\nBom dia.\n</passage>",
        ] {
            assert_eq!(result(answer, "passage"), "Bom dia.", "{answer}");
        }
    }
}
