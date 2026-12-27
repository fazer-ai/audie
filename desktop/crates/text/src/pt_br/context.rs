//! The state of one normalization: the text no pass may rewrite, and the log
//! of the edits the passes make.

use std::sync::LazyLock;

use audie_timeline::OffsetMap;
use regex::Regex;

use super::rewrite::replace_caps;
use super::scan::re;

/// Text the passes must not rewrite (a dictionary term, an amount too big
/// to read, a version) is swapped for a placeholder word while they run:
/// lowercase letters no rule acts on, between markers that do not occur in
/// the text. The originals are put back at the end.
pub(super) const SHIELD_OPEN: &str = "qzxv";
pub(super) const SHIELD_CLOSE: &str = "vxzq";

/// The maps of the rewrites a stage made, in order. `None` in an entry: a
/// rewrite whose edits did not form a valid map.
pub(super) type EditLog = Vec<Option<OffsetMap>>;

/// Handed to every pass of one normalization.
pub(super) struct Context {
    /// The originals behind the placeholders. `None` when the text already
    /// holds a marker: nothing can be shielded then.
    shielded: Option<Vec<String>>,
    /// Present while a mapped stage runs and no rewrite is open: a rewrite
    /// takes it, so one started inside another builds a piece of that one's
    /// replacement ("loja-123.com" read label by label) and records nothing.
    pub(super) log: Option<EditLog>,
}

impl Context {
    /// `None` when `text` already holds a marker.
    pub(super) fn shielding(text: &str) -> Option<Self> {
        let free = !text.contains(SHIELD_OPEN) && !text.contains(SHIELD_CLOSE);
        free.then(|| Self {
            shielded: Some(Vec::new()),
            log: None,
        })
    }

    /// A context in which [`Self::protect`] does nothing.
    pub(super) fn unshielded() -> Self {
        Self {
            shielded: None,
            log: None,
        }
    }

    /// `text` kept exactly as written by every later pass. Without a shield
    /// it is returned as is.
    pub(super) fn protect(&mut self, text: &str) -> String {
        let Some(originals) = self.shielded.as_mut() else {
            return text.to_string();
        };
        let letters: String = originals
            .len()
            .to_string()
            .bytes()
            .map(|digit| char::from(digit - b'0' + b'a'))
            .collect();
        originals.push(text.to_string());
        format!("{SHIELD_OPEN}{letters}{SHIELD_CLOSE}")
    }

    /// The original text of a placeholder word, lowercased, or the word itself.
    pub(super) fn unshield_word(&self, word: &str) -> String {
        word.strip_prefix(SHIELD_OPEN)
            .and_then(|w| w.strip_suffix(SHIELD_CLOSE))
            .and_then(|letters| self.original(letters))
            .unwrap_or(word)
            .to_lowercase()
    }

    /// The last stage: every placeholder replaced by its original.
    pub(super) fn restore(&mut self, text: &str) -> String {
        static PLACEHOLDER: LazyLock<Regex> =
            LazyLock::new(|| re(&format!("{SHIELD_OPEN}([a-j]+){SHIELD_CLOSE}")));
        let mut out = text.to_string();
        // An original can hold a placeholder of its own (a dictionary term
        // inside an amount kept as written): a few rounds unwrap them all.
        for _ in 0..4 {
            if !PLACEHOLDER.is_match(&out) {
                break;
            }
            out = replace_caps(self, &out, &PLACEHOLDER, |ctx, _, c| {
                ctx.original(&c[1]).map(str::to_string)
            });
        }
        out
    }

    fn original(&self, letters: &str) -> Option<&str> {
        let index = letters.bytes().try_fold(0usize, |index, letter| {
            let digit = usize::from(letter.checked_sub(b'a')?);
            index.checked_mul(10)?.checked_add(digit)
        })?;
        Some(self.shielded.as_ref()?.get(index)?.as_str())
    }
}
