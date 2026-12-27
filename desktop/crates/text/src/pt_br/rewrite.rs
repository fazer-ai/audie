//! Rewriting a text while recording every edit, so that the spelled-out text
//! can be mapped back to the original.

use std::ops::Range;

use audie_timeline::{Edit, OffsetMap};
use regex::{Captures, Match, Regex};

use super::context::{Context, EditLog};
use super::scan::is_word_char;

/// The text of a normalization going through its stages (each pass, and
/// the shield around them), with the composed map when it is mapped.
pub(super) struct Stages {
    source: String,
    text: String,
    /// `None` when no map was asked for, or a stage lost it.
    map: Option<OffsetMap>,
}

impl Stages {
    pub(super) fn new(text: &str, mapped: bool) -> Self {
        Self {
            source: text.to_string(),
            text: text.to_string(),
            map: mapped.then(|| OffsetMap::identity(text.len())),
        }
    }

    pub(super) fn run(
        &mut self,
        ctx: &mut Context,
        stage: impl FnOnce(&mut Context, &str) -> String,
    ) {
        ctx.log = self.map.is_some().then(Vec::new);
        let out = stage(ctx, &self.text);
        let step = ctx
            .log
            .take()
            .and_then(|steps| stage_map(&self.text, &out, steps));
        if self.map.is_some() && step.is_none() {
            tracing::debug!("pt-BR normalizer: a pass changed the text without recording it");
        }
        self.map = self.map.take().zip(step).map(|(map, step)| map.then(&step));
        self.text = out;
    }

    pub(super) fn finish(self) -> (String, Option<OffsetMap>) {
        let map = self
            .map
            .map(|map| without_unchanged_edits(map, &self.source, &self.text));
        (self.text, map)
    }
}

/// The map of one stage from its rewrites, if they chain from `input` to
/// `output` and describe the change.
fn stage_map(input: &str, output: &str, steps: EditLog) -> Option<OffsetMap> {
    let mut map = OffsetMap::identity(input.len());
    for step in steps {
        let step = step?;
        if step.src_len() != map.dst_len() {
            return None;
        }
        map = map.then(&step);
    }
    map.verify(input, output).then_some(map)
}

/// `map` (from `dst` back to `src`) without the edits whose two sides are
/// the same text (a span shielded and put back), which would make a block
/// of what did not change.
fn without_unchanged_edits(map: OffsetMap, src: &str, dst: &str) -> OffsetMap {
    let edits: Vec<Edit> = map
        .edits()
        .iter()
        .filter(|e| src.get(e.src.clone()) != dst.get(e.dst.clone()))
        .cloned()
        .collect();
    if edits.len() == map.edits().len() {
        return map;
    }
    OffsetMap::from_edits(map.src_len(), map.dst_len(), edits).unwrap_or(map)
}

/// `map` with each span of `spans` (in src) that holds exactly one change
/// made into one edit with it: the clock word and the hour a rule read
/// together. A span with several changes was not read as one piece (the
/// candidate "12 mais 2026" is two numbers, not a date), and stays as is.
pub(super) fn whole_spans(map: OffsetMap, spans: &[Range<usize>]) -> OffsetMap {
    let changed = |start: usize, end: usize| {
        map.edits()
            .iter()
            .filter(|e| {
                (e.src.start < end && start < e.src.end)
                    || (e.src.is_empty() && start < e.src.start && e.src.start < end)
            })
            .count()
            == 1
    };
    let mut merged: Vec<Range<usize>> = Vec::new();
    for &Range { start, end } in spans {
        if start >= end || end > map.src_len() || !changed(start, end) {
            continue;
        }
        match merged.last_mut() {
            Some(last) if start < last.end => last.end = last.end.max(end),
            _ => merged.push(start..end),
        }
    }
    if merged.is_empty() {
        return map;
    }
    let edits = merged
        .into_iter()
        .map(|r| Edit {
            src: r.clone(),
            dst: r,
        })
        .collect();
    match OffsetMap::from_edits(map.src_len(), map.src_len(), edits) {
        Ok(spans) => spans.then(&map),
        Err(_) => map,
    }
}

/// Builds the output of one rewrite of a text. It holds the context's edit
/// log until [`Self::finish`] puts it back with the rewrite's own map.
pub(super) struct Rewrite<'a> {
    src: &'a str,
    out: String,
    last: usize,
    log: Option<EditLog>,
    edits: Vec<Edit>,
}

impl<'a> Rewrite<'a> {
    pub(super) fn new(ctx: &mut Context, src: &'a str) -> Self {
        Self {
            src,
            out: String::with_capacity(src.len()),
            last: 0,
            log: ctx.log.take(),
            edits: Vec::new(),
        }
    }

    /// `src[range]` becomes `replacement`. Ranges come in order.
    pub(super) fn replace(&mut self, range: Range<usize>, replacement: &str) {
        self.out.push_str(&self.src[self.last..range.start]);
        let start = self.out.len();
        self.out.push_str(replacement);
        self.last = range.end;
        if self.log.is_some() {
            self.edits.push(Edit {
                src: range,
                dst: start..self.out.len(),
            });
        }
    }

    pub(super) fn finish(mut self, ctx: &mut Context) -> String {
        self.out.push_str(&self.src[self.last..]);
        if let Some(mut log) = self.log {
            log.push(OffsetMap::from_edits(self.src.len(), self.out.len(), self.edits).ok());
            ctx.log = Some(log);
        }
        self.out
    }
}

/// `replace_all` whose closure can decline a match (it is kept as is).
pub(super) fn replace_checked(
    ctx: &mut Context,
    text: &str,
    regex: &Regex,
    mut f: impl FnMut(&mut Context, &str, Match<'_>) -> Option<String>,
) -> String {
    let mut rewrite = Rewrite::new(ctx, text);
    for m in regex.find_iter(text) {
        if let Some(rep) = f(ctx, text, m) {
            rewrite.replace(m.range(), &rep);
        }
    }
    rewrite.finish(ctx)
}

pub(super) fn replace_caps(
    ctx: &mut Context,
    text: &str,
    regex: &Regex,
    mut f: impl FnMut(&mut Context, &str, &Captures<'_>) -> Option<String>,
) -> String {
    let mut rewrite = Rewrite::new(ctx, text);
    for caps in regex.captures_iter(text) {
        let Some(m) = caps.get(0) else {
            continue;
        };
        if let Some(rep) = f(ctx, text, &caps) {
            rewrite.replace(m.range(), &rep);
        }
    }
    rewrite.finish(ctx)
}

/// `regex.replace_all(text, template)`, with `$1` and the like expanded.
/// The words a match copies into its replacement unchanged (the "dia" of
/// "s/dia" becoming "s por dia") stay out of the edit, so each keeps its own
/// place in the map.
pub(super) fn replace_template(
    ctx: &mut Context,
    text: &str,
    regex: &Regex,
    template: &str,
) -> String {
    let mut rewrite = Rewrite::new(ctx, text);
    for caps in regex.captures_iter(text) {
        let Some(m) = caps.get(0) else {
            continue;
        };
        let mut rep = String::new();
        caps.expand(template, &mut rep);
        let (prefix, suffix) = shared_words(m.as_str(), &rep);
        rewrite.replace(
            m.start() + prefix..m.end() - suffix,
            &rep[prefix..rep.len() - suffix],
        );
    }
    rewrite.finish(ctx)
}

/// Bytes of whole words `a` and `b` share at the start and at the end: the
/// shared text stops at a point where both sides have a word boundary.
pub(super) fn shared_words(a: &str, b: &str) -> (usize, usize) {
    let boundary = |s: &str, at: usize| {
        let before = s[..at].chars().next_back().is_none_or(|c| !is_word_char(c));
        let after = s[at..].chars().next().is_none_or(|c| !is_word_char(c));
        before || after
    };
    let mut prefix = 0;
    for ((i, x), y) in a.char_indices().zip(b.chars()) {
        if x != y {
            break;
        }
        let at = i + x.len_utf8();
        if boundary(a, at) && boundary(b, at) {
            prefix = at;
        }
    }
    let (a_rest, b_rest) = (&a[prefix..], &b[prefix..]);
    let mut suffix = 0;
    let mut len = 0;
    for (x, y) in a_rest.chars().rev().zip(b_rest.chars().rev()) {
        if x != y {
            break;
        }
        len += x.len_utf8();
        if boundary(a_rest, a_rest.len() - len) && boundary(b_rest, b_rest.len() - len) {
            suffix = len;
        }
    }
    (prefix, suffix)
}
