//! What the engine speaks of each chunk of a read.
//!
//! The rules are deterministic and run right before synthesis, for every
//! engine: each passage is spelled out by its language's normalizer, then the
//! user's pronunciation dictionary has the last word, with the name of the app
//! said right in Portuguese. They are fixed when the read starts
//! ([`SpeechRules`]), so a chunk never sees a dictionary edited halfway through
//! it.

#[cfg(test)]
mod tests;

use std::sync::LazyLock;

use audie_timeline::align::map_spoken;
use audie_timeline::{OffsetMap, SpokenRun};

use crate::language::{Lang, ReadLanguages, Segment, Segmenter};
use crate::normalizer::for_language;
use crate::pronunciation::{self, PronunciationRule};

/// The rules of one read, for the chunker and for each chunk.
#[derive(Debug, Clone)]
pub struct SpeechRules {
    /// The languages of the read: each passage is in one of them.
    pub languages: ReadLanguages,
    /// Spell out each passage with its language's normalizer (see
    /// [`crate::normalizer`]).
    pub normalize: bool,
    pub dictionary: Vec<PronunciationRule>,
}

impl SpeechRules {
    /// Text spoken as written, in `languages`.
    pub fn new(languages: ReadLanguages) -> Self {
        Self {
            languages,
            normalize: false,
            dictionary: Vec::new(),
        }
    }

    /// The languages whose passages are spelled out: the chunker keeps whole
    /// what their normalizers read together.
    pub(crate) fn normalized_languages(&self) -> impl Iterator<Item = Lang> {
        self.languages.all().filter(|_| self.normalize)
    }
}

/// A chunk ready for the engine.
#[derive(Debug, Clone)]
pub struct PreparedChunk {
    pub index: usize,
    /// Text handed to the engine, in runs, each in its language.
    pub segments: Vec<Segment>,
    /// For each run of `segments`, where it is in the text that was prepared
    /// and how its spoken text maps back there. No maps when the chunk was
    /// rewritten: its words are not the chunk's.
    pub spoken: Vec<SpokenRun>,
    /// The text prepared is a rewrite of the chunk, in other words.
    pub rewritten: bool,
}

impl PreparedChunk {
    /// The text handed to the engine, all runs joined.
    pub fn text(&self) -> String {
        self.segments.iter().map(|s| s.text.as_str()).collect()
    }
}

/// Prepares the chunks of one read, in order.
pub struct ChunkPreparer {
    rules: SpeechRules,
    segmenter: Segmenter,
    /// The language of the last sentence prepared: a short first sentence of
    /// the next chunk keeps it.
    last_language: Lang,
}

impl ChunkPreparer {
    pub fn new(rules: SpeechRules) -> Self {
        Self {
            segmenter: Segmenter::new(rules.languages),
            last_language: rules.languages.primary,
            rules,
        }
    }

    /// The chunk `text` ready to be spoken.
    pub fn prepare(&mut self, index: usize, text: &str) -> PreparedChunk {
        let (runs, last_language) = self.segmenter.split_after(text, self.last_language);
        self.last_language = last_language;
        let mut segments = Vec::with_capacity(runs.len());
        let mut spoken = Vec::with_capacity(runs.len());
        let mut at = 0;
        for run in runs {
            let source = at..at + run.text.len();
            at = source.end;
            let (out, map) = speak_run(&run, &self.rules);
            // The runs put together are the chunk: a run that is not where the
            // sum of the lengths puts it cannot be placed.
            let placed = text.get(source.clone()) == Some(run.text.as_str());
            spoken.push(SpokenRun {
                source,
                map: placed.then_some(map),
            });
            segments.push(Segment::new(out, run.lang));
        }
        PreparedChunk {
            index,
            segments,
            spoken,
            rewritten: false,
        }
    }

    /// [`Self::prepare`] for `rewrite`, the text another step (an LLM) put in
    /// the place of the chunk `original`. A rewrite equal to the chunk keeps the
    /// chunk's words, and so its maps.
    pub fn prepare_rewrite(
        &mut self,
        index: usize,
        original: &str,
        rewrite: &str,
    ) -> PreparedChunk {
        let mut chunk = self.prepare(index, rewrite);
        chunk.rewritten = rewrite != original;
        if chunk.rewritten {
            for run in &mut chunk.spoken {
                run.map = None;
            }
        }
        chunk
    }
}

/// The voice in Portuguese stresses the end of "audie" ("audí"). In English it says it well.
static OWN_NAME: LazyLock<[PronunciationRule; 1]> = LazyLock::new(|| {
    [PronunciationRule {
        id: "audie".into(),
        term: "audie".into(),
        replacement: "áudi".into(),
        case_sensitive: false,
        enabled: true,
    }]
});

/// What the engine speaks of one run, with the map back to the run: the
/// normalizer's and the dictionaries' composed. A normalizer map that does not
/// check out is replaced by an alignment of the two texts, or by one edit for
/// the whole run.
fn speak_run(run: &Segment, rules: &SpeechRules) -> (String, OffsetMap) {
    let source = run.text.as_str();
    let normalizer = for_language(run.lang).filter(|_| rules.normalize);
    let (normalized, normalized_map) = match normalizer {
        Some(normalizer) => {
            // The dictionary's terms are shielded: they still count as the
            // words around a match ("às 14h30" is a clock time), but reach the
            // dictionary exactly as written.
            let terms = pronunciation::match_spans(source, &rules.dictionary);
            let (normalized, recorded) = normalizer.normalize_mapped(source, &terms);
            if normalized != source {
                tracing::debug!(
                    lang = run.lang.tag(),
                    from = source.len(),
                    to = normalized.len(),
                    "run rewritten by the normalizer"
                );
            }
            let map = map_spoken(source, &normalized, recorded);
            (normalized, map)
        }
        None => (source.to_string(), OffsetMap::identity(source.len())),
    };
    let (spoken, dictionary_map) = pronunciation::apply(&normalized, &rules.dictionary);
    if spoken != normalized {
        tracing::debug!(
            from = normalized.len(),
            to = spoken.len(),
            "run rewritten by the dictionary"
        );
    }
    let map = normalized_map.then(&dictionary_map);
    if run.lang != Lang::PtBr {
        return (spoken, map);
    }
    // After the person's rules, so theirs for the same word wins. It also reaches what they wrote as
    // a pronunciation, which then sounds as in the test of the settings.
    let (spoken, name_map) = pronunciation::apply(&spoken, &*OWN_NAME);
    (spoken, map.then(&name_map))
}
