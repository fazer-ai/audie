mod cjk;
mod plan;
mod whole;

use super::*;
use crate::language::{Lang, ReadLanguages};
use crate::pronunciation::PronunciationRule;
use crate::speech::ChunkPreparer;

fn spoken_as_written(lang: Lang) -> SpeechRules {
    SpeechRules::new(ReadLanguages::only(lang))
}

fn pt_br_rules() -> SpeechRules {
    SpeechRules {
        normalize: true,
        ..spoken_as_written(Lang::PtBr)
    }
}

fn with_dictionary(lang: Lang, terms: &[&str]) -> SpeechRules {
    let rule = |term: &&str| PronunciationRule {
        id: term.to_string(),
        term: term.to_string(),
        replacement: "x".into(),
        case_sensitive: false,
        enabled: true,
    };
    SpeechRules {
        dictionary: terms.iter().map(rule).collect(),
        ..spoken_as_written(lang)
    }
}

/// What the engine speaks of `text` on its own.
fn speak(text: &str, rules: &SpeechRules) -> String {
    ChunkPreparer::new(rules.clone()).prepare(0, text).text()
}

fn plan_with(text: &str, rules: &SpeechRules, shorten: bool, limits: ChunkLimits) -> ReadPlan {
    let options = ChunkOptions {
        shorten_first_chunk: shorten,
        ..ChunkOptions::new(limits)
    };
    plan_read(text, rules, &options)
}

fn plan_joined(text: &str, shorten: bool, limits: ChunkLimits) -> ReadPlan {
    let options = ChunkOptions {
        shorten_first_chunk: shorten,
        join_short_sentences: true,
        limits,
    };
    plan_read(text, &spoken_as_written(Lang::PtBr), &options)
}

fn plan(text: &str, lang: Lang) -> ReadPlan {
    plan_with(text, &spoken_as_written(lang), true, ChunkLimits::BUFFERED)
}

fn texts(plan: &ReadPlan) -> Vec<&str> {
    plan.chunks.iter().map(|c| c.text.as_str()).collect()
}

fn sentences(plan: &ReadPlan) -> Vec<&str> {
    plan.sentences
        .iter()
        .map(|s| &plan.display[s.clone()])
        .collect()
}

fn words(text: &str) -> Vec<&str> {
    text.split_whitespace().collect()
}

fn plan_chunks(text: &str, shorten: bool, limits: ChunkLimits, rules: &SpeechRules) -> Vec<String> {
    let plan = plan_with(text, rules, shorten, limits);
    plan.chunks.into_iter().map(|c| c.text).collect()
}

/// [`plan_chunks`] in English, for an engine that returns each chunk whole.
fn playback_chunks(text: &str, shorten: bool) -> Vec<String> {
    plan_chunks(
        text,
        shorten,
        ChunkLimits::BUFFERED,
        &spoken_as_written(Lang::EnUs),
    )
}
