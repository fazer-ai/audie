//! Where the sentences of a text are.

use std::ops::Range;

use super::collapsed::Collapsed;
use super::cuts::Cutter;
use super::trim_range;
use crate::language::Lang;

/// The sentences of `display`, in bytes of the collapsed text, trimmed and
/// in order. sentencex runs on the display text, so a paragraph break or
/// a list item ends a sentence even without a mark.
pub(super) fn plan(
    display: &str,
    collapsed: &Collapsed,
    lang: Lang,
    cutter: &Cutter<'_>,
) -> Vec<Range<usize>> {
    let mut sentences: Vec<Range<usize>> = Vec::new();
    for boundary in sentencex::get_sentence_boundaries(rules_code(lang), display) {
        let range = trim_range(display, boundary.start_byte..boundary.end_byte);
        if range.is_empty() {
            continue;
        }
        let mut sentence = collapsed.collapsed_range(range);
        if let Some(prev) = sentences.last_mut() {
            // sentencex ends a sentence at each CJK mark: the rest of the marks
            // and the closing quotes ("本当に！？", "」") belong to the one before.
            if prev.end == sentence.start {
                let marks = cutter.trailing_marks(sentence.clone());
                prev.end += marks;
                sentence.start += marks;
            }
            // A boundary inside a protected span or a number joins the
            // sentences around it.
            if cutter.joins_sentences(prev.end) || cutter.joins_sentences(sentence.start) {
                prev.end = sentence.end;
                continue;
            }
            if sentence.is_empty() {
                continue;
            }
            // Spaces may follow the marks that went to the sentence before.
            sentence = cutter.trimmed(sentence);
        }
        sentences.push(sentence);
    }
    sentences
}

/// The sentencex code of a language: its tag without the region.
pub(super) fn rules_code(lang: Lang) -> &'static str {
    let tag = lang.tag();
    tag.split('-').next().unwrap_or(tag)
}
