//! User text in a type that does not print itself.

use std::fmt;

/// Text that belongs to the user: a selection, a transcript, the clipboard, a window title.
///
/// It does not print itself, so it can sit in a type that gets logged. There is no `Display`, and
/// reading it takes a call that is easy to search for.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct UserText(String);

impl UserText {
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }

    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }

    #[must_use]
    pub fn into_exposed(self) -> String {
        self.0
    }

    #[must_use]
    pub fn is_blank(&self) -> bool {
        self.0.trim().is_empty()
    }
}

impl fmt::Debug for UserText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "UserText({} bytes)", self.0.len())
    }
}

/// Prints the length of a text instead of the text, for the `Debug` of a type that holds user text as
/// a plain string.
pub struct Redacted<'a>(pub &'a str);

impl fmt::Debug for Redacted<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<{} bytes>", self.0.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_never_shows_in_debug_output() {
        #[derive(Debug)]
        #[allow(dead_code, reason = "only its Debug output matters")]
        struct Holder {
            text: UserText,
        }
        let shown = format!(
            "{:?}",
            Holder {
                text: UserText::new("minha senha")
            }
        );
        assert!(!shown.contains("senha"), "{shown}");
        assert!(shown.contains("11 bytes"), "{shown}");
    }
}
