//! Markdown to the text shown and read aloud.
//!
//! The marks go, and what they meant stays in the words and the punctuation: a
//! heading ends in a period, a list keeps its numbers, a fenced code block is only
//! mentioned. An indented one is read: what apps copy is plain text, where that is
//! how lists look.

mod html;
mod inline;
mod renderer;
#[cfg(test)]
mod tests;
mod words;

use pulldown_cmark::{Options, Parser};

use renderer::SpeechTextRenderer;

/// The display text of a Markdown (or plain) selection: what is planned into
/// chunks, highlighted and read.
pub fn to_display_text(text: &str) -> String {
    if text.trim().is_empty() {
        return String::new();
    }

    let mut options = Options::empty();
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_TASKLISTS);
    options.insert(Options::ENABLE_FOOTNOTES);
    options.insert(Options::ENABLE_SMART_PUNCTUATION);

    let parser = Parser::new_ext(text, options);
    let mut renderer = SpeechTextRenderer::new(text);

    for event in parser {
        renderer.handle_event(event);
    }

    renderer.finish()
}
