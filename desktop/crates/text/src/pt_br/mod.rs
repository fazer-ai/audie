//! Deterministic pt-BR text normalizer: writes out what espeak-ng would
//! otherwise read literally (money, numbers, dates, hours, units, ids,
//! acronyms, domains) the way a Brazilian speaker says it.
//!
//! It runs on every chunk of a read whose voice speaks pt-BR, after the
//! optional LLM preprocessing, so it must leave text that is already
//! written out alone: every rule needs digits, symbols, an uppercase
//! acronym or a domain to act, and its own output has none of them
//! (normalizing twice changes nothing).
//!
//! Choices made by ear (Kokoro voices pf_dora, pm_alex and pm_santa,
//! checked with whisper):
//! - The `.ai` of a domain is spoken "êi ai" (espeak: /ˈei ˈaɪ/, like the
//!   English letters), which whisper heard as ".ai" with all three voices.
//!   "ei ai" (/ˈeɪ ˈaɪ/) was misheard with one voice and "ai" alone sounds
//!   like the interjection.
//! - Byte units are written "gigabaites": espeak reads "gigabytes" as
//!   /ʒiɡabˈitʃys/, which whisper heard as "gigabits" with all three
//!   voices, and "gigabaites" (/ʒiɡabˈaɪtʃys/) as "gigabytes".
//! - Acronyms are spelled with the pt-BR letter names ("cê pê efe") unless
//!   they read as a word (ONU, FIFA, NASA). espeak would otherwise read
//!   IBGE as the word "íbji".
//!
//! Amounts are exact: money is computed in integers (no float), a sign is
//! read ("R$ -10,50" is "menos dez reais e cinquenta centavos"), and a value
//! too big to say (above 999 trilhões) or not valid pt-BR notation is left
//! exactly as written, symbol and digits together. Dollar amounts may also
//! use the US decimal point with exactly two decimals ("US$ 12.50" is "doze
//! dólares e cinquenta centavos"), the way Brazilian texts quote prices in
//! dollars. With three digits after the point it is the pt-BR thousands
//! separator ("US$ 1.500" is "mil e quinhentos dólares").
//!
//! Known limitation: the rules apply to the whole run they are given,
//! including a quotation in another language that detection left in it.
//! Versions are protected in any language ("Version 1.250 is ready" stays),
//! but a number or acronym inside an English sentence is still read in
//! pt-BR.
//!
//! Each rule family is a [`Pass`] in a module of its own, and [`PASSES`] is
//! the order they run in. The [`Context`] keeps what no pass may rewrite and
//! records every edit, so the result comes with its map.

mod acronyms;
mod context;
mod dates;
mod hours;
mod ids;
mod money;
mod nouns;
mod numbers;
mod ordinals;
mod rewrite;
mod roman;
mod scan;
mod spans;
mod symbols;
#[cfg(test)]
mod tests;
mod units;
mod versions;
mod web;

use std::ops::Range;

use audie_timeline::OffsetMap;

use crate::normalizer::Normalizer;
use context::Context;
use rewrite::{Rewrite, Stages, whole_spans};

/// The pt-BR normalizer.
pub(crate) struct PtBr;

impl Normalizer for PtBr {
    /// What the normalizer reads as one piece ([`Self::protected_spans`]) comes
    /// back as one edit when any of it changed, so "às catorze e trinta" maps
    /// back to "às 14h30".
    fn normalize_mapped(
        &self,
        text: &str,
        protected: &[Range<usize>],
    ) -> (String, Option<OffsetMap>) {
        let (out, map) = normalize_with(text, protected, true);
        (
            out,
            map.map(|map| whole_spans(map, &spans::protected_spans(text))),
        )
    }

    fn normalize(&self, text: &str, protected: &[Range<usize>]) -> String {
        normalize_with(text, protected, false).0
    }

    fn protected_spans(&self, text: &str) -> Vec<Range<usize>> {
        spans::protected_spans(text)
    }
}

/// A rule family: the text with its forms spelled out.
type Pass = fn(&mut Context, &str) -> String;

const PASSES: &[Pass] = &[
    versions::versions,
    web::urls_and_emails,
    symbols::abbreviations,
    ids::ids,
    dates::dates,
    hours::hours,
    money::money,
    units::percent,
    ordinals::ordinals,
    units::dimensions,
    units::units,
    ids::ranges,
    roman::roman_numerals,
    // Before numbers, so a number inside a domain is read with it in one
    // pass ("loja-123.com"), as in a URL host.
    web::domains,
    numbers::numbers,
    symbols::symbols,
    acronyms::acronyms,
];

/// `text` spelled out, with its map when `mapped`. The map is `None` when a
/// pass changed the text without recording how.
fn normalize_with(
    text: &str,
    protected: &[Range<usize>],
    mapped: bool,
) -> (String, Option<OffsetMap>) {
    if !text
        .chars()
        .any(|c| c.is_ascii_digit() || c.is_ascii_uppercase() || "$€%&+=@.ºª°".contains(c))
    {
        return (text.to_string(), Some(OffsetMap::identity(text.len())));
    }
    let Some(mut ctx) = Context::shielding(text) else {
        return (normalize_unshielded(text, protected), None);
    };
    let mut stages = Stages::new(text, mapped);
    stages.run(&mut ctx, |ctx, s| {
        let mut rewrite = Rewrite::new(ctx, s);
        let mut last = 0;
        for span in protected {
            let (Some(_), Some(term)) = (s.get(last..span.start), s.get(span.clone())) else {
                continue;
            };
            rewrite.replace(span.clone(), &ctx.protect(term));
            last = span.end;
        }
        rewrite.finish(ctx)
    });
    for pass in PASSES {
        stages.run(&mut ctx, pass);
    }
    stages.run(&mut ctx, Context::restore);
    stages.finish()
}

/// For a text that holds the placeholder markers: protected spans are
/// normalized around, without context, and nothing else is shielded. Rare
/// enough that the caller aligns the texts instead of getting a map.
fn normalize_unshielded(text: &str, protected: &[Range<usize>]) -> String {
    let mut ctx = Context::unshielded();
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for span in protected {
        let (Some(before), Some(term)) = (text.get(last..span.start), text.get(span.clone()))
        else {
            continue;
        };
        out.push_str(&run_passes(&mut ctx, before));
        out.push_str(term);
        last = span.end;
    }
    out.push_str(&run_passes(&mut ctx, text.get(last..).unwrap_or("")));
    out
}

fn run_passes(ctx: &mut Context, text: &str) -> String {
    PASSES
        .iter()
        .fold(text.to_string(), |text, pass| pass(ctx, &text))
}
