//! Deterministic text rules applied to every chunk right before synthesis,
//! after the optional LLM preprocessing, for every engine: the user's
//! pronunciation dictionary is the last word on what the engine speaks.
//!
//! The rules of a read are fixed when it starts ([`TextRules`]), so a chunk
//! never sees a dictionary edited halfway through the read. Applying them
//! is pure: it runs on the preprocessing thread (or inline) for each chunk
//! and must not block or fail.

use std::sync::{Arc, Mutex};

use crate::language::{self, Lang, ReadLanguages, Segment};
use crate::pronunciation::{self, PronunciationRule};
use crate::timeline::align::map_spoken;
use crate::timeline::{OffsetMap, SpokenRun};

/// The rules of one read.
#[derive(Debug, Clone)]
pub struct TextRules {
    request_id: u64,
    dictionary: Vec<PronunciationRule>,
    /// The languages of the read: each passage is in one of them.
    languages: ReadLanguages,
    /// Spell out each passage with its language's normalizer.
    normalize: bool,
    /// The language of the last sentence of the chunk before: the chunks of
    /// a read are prepared in order, and a short first sentence keeps it.
    last_language: Arc<Mutex<Option<Lang>>>,
}

impl Default for TextRules {
    fn default() -> Self {
        Self::new(0, Vec::new())
    }
}

impl TextRules {
    pub fn new(request_id: u64, dictionary: Vec<PronunciationRule>) -> Self {
        Self {
            request_id,
            dictionary,
            languages: ReadLanguages::only(Lang::EnUs),
            normalize: false,
            last_language: Arc::new(Mutex::new(None)),
        }
    }

    /// The languages of the read, and whether each passage is spelled out
    /// by its language's normalizer (see [`crate::normalizer`]).
    pub fn reading(mut self, languages: ReadLanguages, normalize: bool) -> Self {
        self.languages = languages;
        self.normalize = normalize;
        self
    }

    /// A read in pt-BR only, normalized or not.
    #[cfg(test)]
    pub fn normalizing_pt_br(self, normalize: bool) -> Self {
        self.reading(ReadLanguages::only(Lang::PtBr), normalize)
    }

    /// The languages of the read whose passages are spelled out (the
    /// chunker keeps what their normalizers read together whole).
    pub fn normalized_languages(&self) -> Vec<Lang> {
        if !self.normalize {
            return Vec::new();
        }
        self.languages.all().collect()
    }

    /// The dictionary rules of the read (the chunker keeps their terms whole).
    pub fn dictionary(&self) -> &[PronunciationRule] {
        &self.dictionary
    }

    /// No rules: the text is spoken as it is.
    #[cfg(test)]
    pub fn none() -> Self {
        Self::default()
    }
}

/// Returns the text the engine will speak for one chunk of the read.
#[cfg(test)]
pub fn apply_text_rules(text: &str, rules: &TextRules) -> String {
    apply_text_rules_by_language(text, rules)
        .into_iter()
        .map(|s| s.text)
        .collect()
}

/// The runs of one chunk, each in its language (see [`language::segments`]),
/// with the text the engine will speak: spelled out by the run's language
/// normalizer, then rewritten by the dictionary.
#[cfg(test)]
pub fn apply_text_rules_by_language(text: &str, rules: &TextRules) -> Vec<Segment> {
    apply_text_rules_mapped(text, rules).0
}

/// [`apply_text_rules_by_language`] with, for each run, where it is in
/// `text` and the map from its spoken text back there (see [`SpokenRun`]).
/// The map is the normalizer's and the dictionary's composed. A
/// normalizer map that does not check out is replaced by an alignment of
/// the two texts, or by one edit for the whole run.
pub fn apply_text_rules_mapped(text: &str, rules: &TextRules) -> (Vec<Segment>, Vec<SpokenRun>) {
    let runs = {
        let mut last = rules
            .last_language
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let previous = last.unwrap_or(rules.languages.primary);
        let (runs, after) = language::segments_after(text, &rules.languages, previous);
        *last = Some(after);
        runs
    };
    let mut segments = Vec::with_capacity(runs.len());
    let mut spoken = Vec::with_capacity(runs.len());
    let mut at = 0;
    for segment in runs {
        let source = at..at + segment.text.len();
        at = source.end;
        let (out, map) = apply_to_run(&segment.text, segment.lang, rules);
        // The runs put together are the chunk: a run that is not where the
        // sum of the lengths puts it cannot be placed.
        let placed = text.get(source.clone()) == Some(segment.text.as_str());
        spoken.push(SpokenRun {
            source,
            map: placed.then_some(map),
        });
        segments.push(Segment {
            text: out,
            lang: segment.lang,
        });
    }
    (segments, spoken)
}

fn apply_to_run(text: &str, lang: Lang, rules: &TextRules) -> (String, OffsetMap) {
    let normalizer = crate::normalizer::for_language(lang).filter(|_| rules.normalize);
    let (text, normalized_map) = if let Some(normalizer) = normalizer {
        // The dictionary's terms are shielded: they still count as the
        // words around a match ("às 14h30" is a clock time), but reach the
        // dictionary exactly as written.
        let spans = pronunciation::match_spans(text, &rules.dictionary);
        let (normalized, recorded) = normalizer.normalize_mapped(text, &spans);
        if normalized != text {
            log::debug!(
                "{} normalizer rewrote {} chars into {} chars (read {})",
                lang.tag(),
                text.chars().count(),
                normalized.chars().count(),
                rules.request_id
            );
        }
        let map = map_spoken(text, &normalized, recorded);
        (normalized, map)
    } else {
        (text.to_string(), OffsetMap::identity(text.len()))
    };
    if rules.dictionary.is_empty() {
        return (text, normalized_map);
    }
    let (output, dictionary_map) = pronunciation::apply_mapped(&text, &rules.dictionary);
    if output != text {
        log::debug!(
            "Pronunciation dictionary rewrote {} chars into {} chars (read {})",
            text.chars().count(),
            output.chars().count(),
            rules.request_id
        );
    }
    (output, normalized_map.then(&dictionary_map))
}

#[cfg(test)]
mod tests {
    use super::{apply_text_rules, apply_text_rules_mapped, TextRules};
    use crate::pronunciation::PronunciationRule;

    fn rule(term: &str, replacement: &str) -> PronunciationRule {
        PronunciationRule {
            id: term.into(),
            term: term.into(),
            replacement: replacement.into(),
            case_sensitive: false,
            enabled: true,
        }
    }

    #[test]
    fn no_rules_leaves_text_unchanged() {
        assert_eq!(
            apply_text_rules("R$ 0,00 e US$ 139", &TextRules::none()),
            "R$ 0,00 e US$ 139"
        );
    }

    #[test]
    fn the_dictionary_of_the_read_rewrites_each_chunk() {
        let rules = TextRules::new(7, vec![rule("fazer.ai", "fazer ponto ei ai")]);
        assert_eq!(
            apply_text_rules("Veja o fazer.ai hoje.", &rules),
            "Veja o fazer ponto ei ai hoje."
        );
        assert_eq!(apply_text_rules("Nada aqui.", &rules), "Nada aqui.");
    }

    #[test]
    fn the_pt_br_normalizer_runs_only_when_the_read_speaks_pt_br() {
        let text = "Custa R$ 1.234,56 desde 27/11/2026.";
        assert_eq!(apply_text_rules(text, &TextRules::none()), text);
        let pt_br = TextRules::none().normalizing_pt_br(true);
        assert_eq!(
            apply_text_rules(text, &pt_br),
            "Custa mil duzentos e trinta e quatro reais e cinquenta e seis centavos \
             desde vinte e sete de novembro de dois mil e vinte e seis."
        );
    }

    /// Each passage is spelled out by its own language's normalizer: the
    /// English passage of a pt-BR read reaches the engine as written.
    #[test]
    fn each_passage_is_normalized_in_its_language() {
        use crate::language::{Lang, ReadLanguages};
        let pt_en = ReadLanguages::pair(Lang::PtBr, Lang::EnUs);
        let rules = TextRules::none().reading(pt_en, true);
        assert_eq!(
            apply_text_rules(
                "Custa R$ 10. Please check the API before you leave at 5.",
                &rules
            ),
            "Custa dez reais. Please check the API before you leave at 5."
        );
        // A fresh read: the rules remember the language a read ended in.
        let rules = TextRules::none().reading(pt_en, true);
        let runs = super::apply_text_rules_by_language(
            "Custa R$ 10. Please check the API before you leave at 5.",
            &rules,
        );
        assert_eq!(
            runs.iter().map(|r| r.lang).collect::<Vec<_>>(),
            vec![Lang::PtBr, Lang::EnUs]
        );
        // An English main language with a Portuguese passage: the
        // Portuguese is spelled out, the English is not.
        let en_pt = ReadLanguages::pair(Lang::EnUs, Lang::PtBr);
        let rules = TextRules::none().reading(en_pt, true);
        assert_eq!(
            apply_text_rules(
                "The total is 10 dollars. A conta deu R$ 10 e foi paga ontem.",
                &rules
            ),
            "The total is 10 dollars. A conta deu dez reais e foi paga ontem."
        );
    }

    /// The dictionary keeps the last word: its terms reach it as written,
    /// and the normalizer handles the text around them.
    #[test]
    fn dictionary_terms_are_left_to_the_dictionary() {
        let rules = TextRules::new(
            1,
            vec![rule("fazer.ai", "fêizer ei ai"), rule("IBGE", "IBGE")],
        )
        .normalizing_pt_br(true);
        assert_eq!(
            apply_text_rules("A fazer.ai e o IBGE cobram R$ 10.", &rules),
            "A fêizer ei ai e o IBGE cobram dez reais."
        );
    }

    /// A dictionary term inside an amount (here only its scale) keeps the
    /// whole amount as written: reading the rest would change its value.
    #[test]
    fn a_dictionary_term_inside_an_amount_keeps_the_amount_whole() {
        let rules = TextRules::new(1, vec![rule("mil", "mil")]).normalizing_pt_br(true);
        assert_eq!(
            apply_text_rules("Custa R$ 2 mil.", &rules),
            "Custa R$ 2 mil."
        );
        let rules = TextRules::new(1, vec![rule("milhões", "milhões")]).normalizing_pt_br(true);
        assert_eq!(
            apply_text_rules("Faturou R$ 2,5 milhões e R$ 3", &rules),
            "Faturou R$ 2,5 milhões e três reais"
        );
    }

    /// The normalizer reads the whole chunk, dictionary terms included, so
    /// a term can still decide a reading around it, but it never edits
    /// inside one.
    #[test]
    fn dictionary_terms_keep_their_context_for_the_normalizer() {
        let rules = TextRules::new(1, vec![rule("às", "às")]).normalizing_pt_br(true);
        assert_eq!(
            apply_text_rules("Chegou às 14h30", &rules),
            "Chegou às catorze e trinta"
        );
        let rules = TextRules::new(1, vec![rule("pessoas", "pessoas")]).normalizing_pt_br(true);
        assert_eq!(apply_text_rules("2 pessoas", &rules), "duas pessoas");
        let rules = TextRules::new(1, vec![rule("Version", "Version")]).normalizing_pt_br(true);
        assert_eq!(
            apply_text_rules("Version 1.250 is ready, versão 2.3 também", &rules),
            "Version 1.250 is ready, versão 2.3 também"
        );
        let rules = TextRules::new(1, vec![rule("versão", "versão")]).normalizing_pt_br(true);
        assert_eq!(
            apply_text_rules("a versão v1.2 e a versão 3", &rules),
            "a versão v1.2 e a versão três"
        );
        let rules = TextRules::new(1, vec![rule("R$ 5", "cinco pila")]).normalizing_pt_br(true);
        assert_eq!(
            apply_text_rules("Custa R$ 5 ou R$ 6", &rules),
            "Custa cinco pila ou seis reais"
        );
    }

    /// Each word the engine speaks, with the stretch of `text` it maps back
    /// to. Checks that every run's map describes its text.
    fn words_back(text: &str, rules: &TextRules) -> (String, Vec<(String, String)>) {
        let (segments, spoken) = apply_text_rules_mapped(text, rules);
        assert_eq!(segments.len(), spoken.len());
        let mut words = Vec::new();
        let mut said = String::new();
        for (segment, run) in segments.iter().zip(&spoken) {
            let map = run.map.as_ref().expect("a map for the run");
            let source = &text[run.source.clone()];
            assert!(map.verify(source, &segment.text), "{source:?}");
            said.push_str(&segment.text);
            let spoken = segment.text.as_str();
            let mut start = None;
            for (i, c) in spoken.char_indices().chain([(spoken.len(), ' ')]) {
                match (c.is_alphanumeric(), start) {
                    (true, None) => start = Some(i),
                    (false, Some(s)) => {
                        let back = map.map_back(s..i);
                        let back = run.source.start + back.start..run.source.start + back.end;
                        words.push((spoken[s..i].to_string(), text[back].to_string()));
                        start = None;
                    }
                    _ => {}
                }
            }
        }
        (said, words)
    }

    fn blocks_of(words: &[(String, String)], block: &str) -> Vec<String> {
        words
            .iter()
            .filter(|(_, back)| back == block)
            .map(|(word, _)| word.clone())
            .collect()
    }

    #[test]
    fn a_year_spoken_as_six_words_is_one_block() {
        let rules = TextRules::none().normalizing_pt_br(true);
        let (said, words) = words_back("Em 2026 vamos.", &rules);
        assert_eq!(said, "Em dois mil e vinte e seis vamos.");
        assert_eq!(
            blocks_of(&words, "2026"),
            ["dois", "mil", "e", "vinte", "e", "seis"]
        );
        assert_eq!(blocks_of(&words, "Em"), ["Em"]);
        assert_eq!(blocks_of(&words, "vamos"), ["vamos"]);
    }

    #[test]
    fn an_amount_is_one_block_with_its_currency() {
        let rules = TextRules::none().normalizing_pt_br(true);
        let (said, words) = words_back("Custa R$ 15,90.", &rules);
        assert_eq!(said, "Custa quinze reais e noventa centavos.");
        assert_eq!(
            blocks_of(&words, "R$ 15,90"),
            ["quinze", "reais", "e", "noventa", "centavos"]
        );
    }

    #[test]
    fn an_abbreviation_and_a_clock_time_with_its_cue_are_blocks() {
        let rules = TextRules::none().normalizing_pt_br(true);
        let (said, words) = words_back("O Dr. Silva chegou às 14h30.", &rules);
        assert_eq!(said, "O doutor Silva chegou às catorze e trinta.");
        assert_eq!(blocks_of(&words, "Dr."), ["doutor"]);
        assert_eq!(
            blocks_of(&words, "às 14h30"),
            ["às", "catorze", "e", "trinta"]
        );
        assert_eq!(blocks_of(&words, "Silva"), ["Silva"]);
        assert_eq!(blocks_of(&words, "chegou"), ["chegou"]);
    }

    #[test]
    fn a_spelled_acronym_is_one_block() {
        let rules = TextRules::none().normalizing_pt_br(true);
        let (said, words) = words_back("O IBGE divulgou.", &rules);
        assert_eq!(said, "O i bê gê é divulgou.");
        assert_eq!(blocks_of(&words, "IBGE"), ["i", "bê", "gê", "é"]);
    }

    #[test]
    fn a_date_is_one_block() {
        let rules = TextRules::none().normalizing_pt_br(true);
        let (said, words) = words_back("Desde 27/11/2026.", &rules);
        assert_eq!(
            said,
            "Desde vinte e sete de novembro de dois mil e vinte e seis."
        );
        assert_eq!(
            blocks_of(&words, "27/11/2026").join(" "),
            "vinte e sete de novembro de dois mil e vinte e seis"
        );
        assert_eq!(blocks_of(&words, "Desde"), ["Desde"]);
    }

    #[test]
    fn a_dictionary_term_is_one_block() {
        let rule = rule("fazer.ai", "fazer ponto ei ai");
        for normalize in [false, true] {
            let rules = TextRules::new(1, vec![rule.clone()]).normalizing_pt_br(normalize);
            let (said, words) = words_back("Veja o fazer.ai hoje.", &rules);
            assert_eq!(said, "Veja o fazer ponto ei ai hoje.");
            assert_eq!(
                blocks_of(&words, "fazer.ai"),
                ["fazer", "ponto", "ei", "ai"]
            );
            assert_eq!(blocks_of(&words, "hoje"), ["hoje"]);
        }
    }

    /// The normalizer and the dictionary compose: the dictionary rewrites
    /// a term the normalizer left alone, in the same run.
    #[test]
    fn the_normalizer_and_the_dictionary_maps_compose() {
        let rules = TextRules::new(1, vec![rule("IBGE", "instituto")]).normalizing_pt_br(true);
        let (said, words) = words_back("O IBGE cobra R$ 10 em 2026.", &rules);
        assert_eq!(
            said,
            "O instituto cobra dez reais em dois mil e vinte e seis."
        );
        assert_eq!(blocks_of(&words, "IBGE"), ["instituto"]);
        assert_eq!(blocks_of(&words, "R$ 10"), ["dez", "reais"]);
        assert_eq!(blocks_of(&words, "2026").len(), 6);
    }

    /// Each run knows where it is in the chunk, and its map is its own.
    #[test]
    fn each_run_is_placed_in_the_chunk() {
        use crate::language::{Lang, ReadLanguages};
        let text = "Custa R$ 10. Please check the API before you leave at 5.";
        let rules = TextRules::none().reading(ReadLanguages::pair(Lang::PtBr, Lang::EnUs), true);
        let (segments, spoken) = apply_text_rules_mapped(text, &rules);
        assert_eq!(segments.len(), 2);
        assert_eq!(spoken[0].source.start, 0);
        assert_eq!(spoken[0].source.end, spoken[1].source.start);
        assert_eq!(spoken[1].source.end, text.len());
        assert!(spoken[1].map.as_ref().unwrap().is_identity());
        // A fresh read: the rules remember the language a read ended in.
        let rules = TextRules::none().reading(ReadLanguages::pair(Lang::PtBr, Lang::EnUs), true);
        let (_, words) = words_back(text, &rules);
        assert_eq!(blocks_of(&words, "R$ 10"), ["dez", "reais"]);
        assert_eq!(blocks_of(&words, "5"), ["5"]);
    }
}
