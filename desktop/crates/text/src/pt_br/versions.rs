//! Version numbers, kept as written.

use std::sync::LazyLock;

use regex::Regex;

use super::context::Context;
use super::context::{SHIELD_CLOSE, SHIELD_OPEN};
use super::rewrite::replace_caps;
use super::scan::{char_after, is_word_char, re};

/// A version word and the version after it. Shared with the chunker, which
/// keeps the two in one chunk.
pub(super) const VERSION_PATTERN: &str = r"(?i)\b(?:(?:versão|versao|versões|versoes|version|versions|versión|versiones|release|build|ver\.)\s*v?|v)(\d+(?:[.,]\d+)+)";

/// A version after a version word, in any language ("versão 1.002.003",
/// "Version 1.250", "release 2.3", "v1.2"), is kept exactly as written: read
/// as a pt-BR number it would become "um milhão dois mil e três".
pub(super) fn versions(ctx: &mut Context, text: &str) -> String {
    static VERSION: LazyLock<Regex> = LazyLock::new(|| re(VERSION_PATTERN));
    // A version word the dictionary shields ("Version" → "Version") still
    // makes the number after it a version.
    static SHIELDED_CUE: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(
            r"{SHIELD_OPEN}[a-j]+{SHIELD_CLOSE}(\s*v?)(\d+(?:[.,]\d+)+)"
        ))
    });
    static CUE_WORD: LazyLock<Regex> = LazyLock::new(|| {
        re(
            r"(?i)^(?:versão|versao|versões|versoes|version|versions|versión|versiones|release|build|ver\.)$",
        )
    });
    let text = replace_caps(ctx, text, &SHIELDED_CUE, |ctx, text, c| {
        let m = c.get(0)?;
        let number = c.get(2)?;
        if char_after(text, m.end()).is_some_and(is_word_char) {
            return None;
        }
        let cue = text.get(m.start()..c.get(1)?.start())?;
        if !CUE_WORD.is_match(ctx.unshield_word(cue).trim()) {
            return None;
        }
        Some(format!("{cue}{}{}", &c[1], ctx.protect(number.as_str())))
    });
    replace_caps(ctx, &text, &VERSION, |ctx, text, c| {
        let m = c.get(0)?;
        let number = c.get(1)?;
        if char_after(text, m.end()).is_some_and(is_word_char) {
            return None;
        }
        let prefix = text.get(m.start()..number.start())?;
        Some(format!("{prefix}{}", ctx.protect(number.as_str())))
    })
}
