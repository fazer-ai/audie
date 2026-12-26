//! Finding the terms of the dictionary in a text and replacing them.

use std::ops::Range;

use audie_timeline::{Edit, OffsetMap};

use super::PronunciationRule;
use super::canonical::{TermKey, View, segment};

/// Apply every enabled rule to `text`.
///
/// Matching rules:
/// - Text and terms are compared in a canonical form: Unicode NFC (so "café"
///   typed composed matches a decomposed copy), curly quotes and apostrophes
///   folded to straight ones, "…" read as "...", and any run of whitespace
///   read as one space. The output keeps the original text around matches.
/// - A term matches whole user-perceived characters (graphemes), never part
///   of one, so a base letter never matches without its combining marks.
/// - A term matches as a whole word: where the term starts (or ends) with a
///   letter, digit, mark or `_`, the neighbouring character in the text must
///   not be one. Where it starts (or ends) with punctuation, as in "C++", no
///   boundary is required on that side.
/// - Punctuation inside the term ("fazer.ai", "Node.js") must match exactly.
/// - Case is ignored unless the rule is case-sensitive.
/// - Longer terms (by canonical length) are placed first, so a longer term
///   wins over any shorter term it overlaps. Between terms of the same length,
///   the earlier rule wins.
/// - Every rule matches against the original text only, so a replacement is
///   never rewritten again by another rule (or by itself).
///
/// Comes with the map from the output back to `text`: each match is one edit,
/// so a replacement read as several words maps back to the term.
pub fn apply(text: &str, rules: &[PronunciationRule]) -> (String, OffsetMap) {
    let matches = find_matches(text, rules);
    if matches.is_empty() {
        return (text.to_string(), OffsetMap::identity(text.len()));
    }
    let mut output = String::with_capacity(text.len());
    let mut edits = Vec::with_capacity(matches.len());
    let mut cursor = 0;
    for (span, replacement) in matches {
        output.push_str(&text[cursor..span.start]);
        let at = output.len();
        output.push_str(replacement);
        cursor = span.end;
        edits.push(Edit {
            src: span,
            dst: at..output.len(),
        });
    }
    output.push_str(&text[cursor..]);
    // Matches are ordered and disjoint, so the edits always form a map.
    let map = OffsetMap::from_edits(text.len(), output.len(), edits)
        .unwrap_or_else(|_| OffsetMap::whole(text.len(), output.len()));
    (output, map)
}

/// Bytes of `text` that [`apply`] would replace, in order.
pub fn match_spans(text: &str, rules: &[PronunciationRule]) -> Vec<Range<usize>> {
    find_matches(text, rules)
        .into_iter()
        .map(|(span, _)| span)
        .collect()
}

/// Bytes and replacement of every match in `text`, in order.
fn find_matches<'r>(text: &str, rules: &'r [PronunciationRule]) -> Vec<(Range<usize>, &'r str)> {
    let mut prepared: Vec<(TermKey, &PronunciationRule)> = rules
        .iter()
        .filter(|rule| rule.enabled)
        .map(|rule| (TermKey::new(&rule.term, rule.case_sensitive), rule))
        .filter(|(key, _)| !key.units.is_empty())
        .collect();
    if prepared.is_empty() || text.is_empty() {
        return Vec::new();
    }
    // Stable sort: equal lengths keep the user's order.
    prepared.sort_by_key(|(key, _)| std::cmp::Reverse(key.units.len()));

    let segments = segment(text);
    let exact = View::new(&segments, false);
    let folded = View::new(&segments, true);
    let count = segments.len();
    let mut claimed = vec![false; count];
    let mut matches: Vec<(Range<usize>, &str)> = Vec::new();

    for (key, rule) in &prepared {
        let view = if rule.case_sensitive { &exact } else { &folded };
        // Every unit offset where the term occurs, found in one linear
        // pass, and how many segments before each one earlier rules
        // claimed (this rule's own claims are all behind `c`).
        let occurs = occurrences(&view.units, &key.units);
        let mut claimed_before = Vec::with_capacity(count + 1);
        let mut claims = 0usize;
        claimed_before.push(claims);
        for taken in &claimed {
            claims += usize::from(*taken);
            claimed_before.push(claims);
        }
        let mut c = 0;
        while c < count {
            if claimed[c] || (key.starts_word && c > 0 && segments[c - 1].is_word) {
                c += 1;
                continue;
            }
            let Some(k) = occurs[view.first_unit[c]]
                .then(|| view.end_segment(c, key.units.len()))
                .flatten()
            else {
                c += 1;
                continue;
            };
            if claimed_before[k] != claimed_before[c]
                || (key.ends_word && k < count && segments[k].is_word)
            {
                c += 1;
                continue;
            }
            claimed[c..k].fill(true);
            matches.push((segments[c].start..segments[k - 1].end, &rule.replacement));
            c = k;
        }
    }

    matches.sort_by_key(|(span, _)| span.start);
    matches
}

/// `found[i]` is whether `needle` occurs in `haystack` at offset `i`
/// (Knuth-Morris-Pratt: linear in both lengths). One extra entry for the
/// end, always `false`.
pub(super) fn occurrences(haystack: &[char], needle: &[char]) -> Vec<bool> {
    let mut found = vec![false; haystack.len() + 1];
    if needle.is_empty() || needle.len() > haystack.len() {
        return found;
    }
    // failure[i]: length of the longest proper border of needle[..=i].
    let mut failure = vec![0usize; needle.len()];
    let mut k = 0;
    for i in 1..needle.len() {
        while k > 0 && needle[i] != needle[k] {
            k = failure[k - 1];
        }
        if needle[i] == needle[k] {
            k += 1;
        }
        failure[i] = k;
    }
    let mut k = 0;
    for (i, c) in haystack.iter().enumerate() {
        while k > 0 && *c != needle[k] {
            k = failure[k - 1];
        }
        if *c == needle[k] {
            k += 1;
        }
        if k == needle.len() {
            found[i + 1 - k] = true;
            k = failure[k - 1];
        }
    }
    found
}
