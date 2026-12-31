use super::*;

fn reading(
    languages: ReadLanguages,
    normalize: bool,
    dictionary: &[PronunciationRule],
) -> SpeechRules {
    SpeechRules {
        languages,
        normalize,
        dictionary: dictionary.to_vec(),
    }
}

/// A read in English, not normalized.
fn plain(dictionary: &[PronunciationRule]) -> SpeechRules {
    reading(ReadLanguages::only(Lang::EnUs), false, dictionary)
}

/// A normalized read in pt-BR.
fn pt_br(dictionary: &[PronunciationRule]) -> SpeechRules {
    reading(ReadLanguages::only(Lang::PtBr), true, dictionary)
}

/// `text` prepared as the first chunk of a read.
fn prepare(text: &str, rules: &SpeechRules) -> PreparedChunk {
    ChunkPreparer::new(rules.clone()).prepare(0, text)
}

fn speak(text: &str, rules: &SpeechRules) -> String {
    prepare(text, rules).text()
}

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
    assert_eq!(speak("R$ 0,00 e US$ 139", &plain(&[])), "R$ 0,00 e US$ 139");
}

#[test]
fn the_dictionary_of_the_read_rewrites_each_chunk() {
    let rules = plain(&[rule("fazer.ai", "fazer ponto ei ai")]);
    assert_eq!(
        speak("Veja o fazer.ai hoje.", &rules),
        "Veja o fazer ponto ei ai hoje."
    );
    assert_eq!(speak("Nada aqui.", &rules), "Nada aqui.");
}

#[test]
fn the_pt_br_normalizer_runs_only_when_the_read_speaks_pt_br() {
    let text = "Custa R$ 1.234,56 desde 27/11/2026.";
    assert_eq!(speak(text, &plain(&[])), text);
    let pt_br = pt_br(&[]);
    assert_eq!(
        speak(text, &pt_br),
        "Custa mil duzentos e trinta e quatro reais e cinquenta e seis centavos \
         desde vinte e sete de novembro de dois mil e vinte e seis."
    );
}

/// Each passage is spelled out by its own language's normalizer: the
/// English passage of a pt-BR read reaches the engine as written.
#[test]
fn each_passage_is_normalized_in_its_language() {
    let pt_en = ReadLanguages::pair(Lang::PtBr, Lang::EnUs);
    let rules = reading(pt_en, true, &[]);
    assert_eq!(
        speak(
            "Custa R$ 10. Please check the API before you leave at 5.",
            &rules
        ),
        "Custa dez reais. Please check the API before you leave at 5."
    );
    let runs = prepare(
        "Custa R$ 10. Please check the API before you leave at 5.",
        &rules,
    )
    .segments;
    assert_eq!(
        runs.iter().map(|r| r.lang).collect::<Vec<_>>(),
        vec![Lang::PtBr, Lang::EnUs]
    );
    // An English main language with a Portuguese passage: the
    // Portuguese is spelled out, the English is not.
    let en_pt = ReadLanguages::pair(Lang::EnUs, Lang::PtBr);
    let en_pt = reading(en_pt, true, &[]);
    assert_eq!(
        speak(
            "The total is 10 dollars. A conta deu R$ 10 e foi paga ontem.",
            &en_pt
        ),
        "The total is 10 dollars. A conta deu dez reais e foi paga ontem."
    );
}

/// The dictionary keeps the last word: its terms reach it as written,
/// and the normalizer handles the text around them.
#[test]
fn dictionary_terms_are_left_to_the_dictionary() {
    let rules = pt_br(&[rule("fazer.ai", "fêizer ei ai"), rule("IBGE", "IBGE")]);
    assert_eq!(
        speak("A fazer.ai e o IBGE cobram R$ 10.", &rules),
        "A fêizer ei ai e o IBGE cobram dez reais."
    );
}

/// A dictionary term inside an amount (here only its scale) keeps the
/// whole amount as written: reading the rest would change its value.
#[test]
fn a_dictionary_term_inside_an_amount_keeps_the_amount_whole() {
    let rules = pt_br(&[rule("mil", "mil")]);
    assert_eq!(speak("Custa R$ 2 mil.", &rules), "Custa R$ 2 mil.");
    let rules = pt_br(&[rule("milhões", "milhões")]);
    assert_eq!(
        speak("Faturou R$ 2,5 milhões e R$ 3", &rules),
        "Faturou R$ 2,5 milhões e três reais"
    );
}

/// The normalizer reads the whole chunk, dictionary terms included, so
/// a term can still decide a reading around it, but it never edits
/// inside one.
#[test]
fn dictionary_terms_keep_their_context_for_the_normalizer() {
    let rules = pt_br(&[rule("às", "às")]);
    assert_eq!(
        speak("Chegou às 14h30", &rules),
        "Chegou às catorze e trinta"
    );
    let rules = pt_br(&[rule("pessoas", "pessoas")]);
    assert_eq!(speak("2 pessoas", &rules), "duas pessoas");
    let rules = pt_br(&[rule("Version", "Version")]);
    assert_eq!(
        speak("Version 1.250 is ready, versão 2.3 também", &rules),
        "Version 1.250 is ready, versão 2.3 também"
    );
    let rules = pt_br(&[rule("versão", "versão")]);
    assert_eq!(
        speak("a versão v1.2 e a versão 3", &rules),
        "a versão v1.2 e a versão três"
    );
    let rules = pt_br(&[rule("R$ 5", "cinco pila")]);
    assert_eq!(
        speak("Custa R$ 5 ou R$ 6", &rules),
        "Custa cinco pila ou seis reais"
    );
}

/// Each word the engine speaks, with the stretch of `text` it maps back
/// to. Checks that every run's map describes its text.
fn words_back(text: &str, rules: &SpeechRules) -> (String, Vec<(String, String)>) {
    let PreparedChunk {
        segments, spoken, ..
    } = prepare(text, rules);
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
    let rules = pt_br(&[]);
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
    let rules = pt_br(&[]);
    let (said, words) = words_back("Custa R$ 15,90.", &rules);
    assert_eq!(said, "Custa quinze reais e noventa centavos.");
    assert_eq!(
        blocks_of(&words, "R$ 15,90"),
        ["quinze", "reais", "e", "noventa", "centavos"]
    );
}

#[test]
fn an_abbreviation_and_a_clock_time_with_its_cue_are_blocks() {
    let rules = pt_br(&[]);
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
    let rules = pt_br(&[]);
    let (said, words) = words_back("O IBGE divulgou.", &rules);
    assert_eq!(said, "O i bê gê é divulgou.");
    assert_eq!(blocks_of(&words, "IBGE"), ["i", "bê", "gê", "é"]);
}

#[test]
fn a_date_is_one_block() {
    let rules = pt_br(&[]);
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
        let rules = reading(
            ReadLanguages::only(Lang::PtBr),
            normalize,
            std::slice::from_ref(&rule),
        );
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
    let rules = pt_br(&[rule("IBGE", "instituto")]);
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
    let text = "Custa R$ 10. Please check the API before you leave at 5.";
    let rules = reading(ReadLanguages::pair(Lang::PtBr, Lang::EnUs), true, &[]);
    let PreparedChunk {
        segments, spoken, ..
    } = prepare(text, &rules);
    assert_eq!(segments.len(), 2);
    assert_eq!(spoken[0].source.start, 0);
    assert_eq!(spoken[0].source.end, spoken[1].source.start);
    assert_eq!(spoken[1].source.end, text.len());
    assert!(spoken[1].map.as_ref().unwrap().is_identity());
    let (_, words) = words_back(text, &rules);
    assert_eq!(blocks_of(&words, "R$ 10"), ["dez", "reais"]);
    assert_eq!(blocks_of(&words, "5"), ["5"]);
}

/// The next chunk of a read keeps the language the one before ended in, when it
/// starts with a sentence too short to judge.
#[test]
fn a_chunk_follows_the_language_of_the_one_before() {
    let rules = reading(ReadLanguages::pair(Lang::PtBr, Lang::EnUs), true, &[]);
    let mut read = ChunkPreparer::new(rules);
    read.prepare(0, "Please make sure you are on time for the meeting.");
    let next = read.prepare(1, "At 5.");
    assert_eq!(next.index, 1);
    assert_eq!(next.segments, [Segment::new("At 5.", Lang::EnUs)]);
}

/// A rewritten chunk goes through the rules too, is marked, and has no maps:
/// its words are not the chunk's.
#[test]
fn a_rewrite_is_spoken_without_maps() {
    let mut read = ChunkPreparer::new(pt_br(&[]));
    let chunk = read.prepare_rewrite(0, "custa r$ 5", "CUSTA R$ 5");
    assert_eq!(chunk.text(), "CUSTA cinco reais");
    assert!(chunk.rewritten);
    assert_eq!(chunk.spoken.len(), 1);
    assert_eq!(chunk.spoken[0].source, 0.."CUSTA R$ 5".len());
    assert!(chunk.spoken[0].map.is_none());
    // One equal to the chunk is no rewrite: the maps stay.
    let chunk = read.prepare_rewrite(1, "já pronto", "já pronto");
    assert!(!chunk.rewritten);
    assert!(chunk.spoken[0].map.is_some());
}

/// "audie" is said "áudi" in Portuguese with no rule of the person, spelled out or not, and the
/// highlight stays on the word of the text.
#[test]
fn the_app_says_its_own_name_in_portuguese() {
    for normalize in [false, true] {
        let rules = reading(ReadLanguages::only(Lang::PtBr), normalize, &[]);
        for (text, said, name) in [
            ("Abra o audie.", "Abra o áudi.", "audie"),
            ("Audie, leia isto", "áudi, leia isto", "Audie"),
            ("O AUDIE lê", "O áudi lê", "AUDIE"),
            ("O app “audie” lê", "O app “áudi” lê", "audie"),
        ] {
            let (spoken, words) = words_back(text, &rules);
            assert_eq!(spoken, said);
            assert_eq!(blocks_of(&words, name), ["áudi"], "{text}");
        }
        for text in ["Os audies e a audiência", "pasta audie_novo", "audiê"] {
            assert_eq!(speak(text, &rules), text);
        }
    }
    let (spoken, words) = words_back("O fazer.ai audie subiu 5%.", &pt_br(&[]));
    assert_eq!(spoken, "O fazer ponto êi ai áudi subiu cinco por cento.");
    assert_eq!(blocks_of(&words, "audie"), ["áudi"]);
    assert_eq!(blocks_of(&words, "5%"), ["cinco", "por", "cento"]);
}

#[test]
fn an_address_with_the_name_of_the_app_is_still_read_as_an_address() {
    let rules = pt_br(&[]);
    let (spoken, words) = words_back("Veja audie.com hoje", &rules);
    assert_eq!(spoken, "Veja áudi ponto com hoje");
    assert_eq!(blocks_of(&words, "audie.com"), ["áudi", "ponto", "com"]);
    assert_eq!(
        speak("Abra audie.com.br", &rules),
        "Abra áudi ponto com ponto bê erre"
    );
    assert_eq!(speak("Abra audie.dmg", &rules), "Abra áudi.dmg");
}

/// Each run follows its own language: the voice in English already says it well.
#[test]
fn the_name_of_the_app_stays_as_it_is_in_english() {
    let text = "Please open audie before you leave the office.";
    assert_eq!(speak(text, &plain(&[])), text);
    let both = reading(ReadLanguages::pair(Lang::PtBr, Lang::EnUs), true, &[]);
    assert_eq!(
        speak(&format!("Abra o audie agora mesmo. {text}"), &both),
        format!("Abra o áudi agora mesmo. {text}")
    );
}

#[test]
fn a_rule_of_the_person_for_the_name_of_the_app_wins() {
    for (rule, said) in [
        (rule("Audie", "odí"), "O odí lê"),
        (rule("audie lê", "app fala"), "O app fala"),
        // Not another way to say it: the word they wrote is said like anywhere else.
        (rule("audie", "app audie"), "O app áudi lê"),
    ] {
        assert_eq!(speak("O audie lê", &pt_br(&[rule])), said);
    }
    let off = PronunciationRule {
        enabled: false,
        ..rule("audie", "odí")
    };
    assert_eq!(speak("O audie lê", &pt_br(&[off])), "O áudi lê");
}

#[test]
fn a_rewrite_says_the_name_of_the_app_too() {
    let mut read = ChunkPreparer::new(pt_br(&[]));
    let chunk = read.prepare_rewrite(0, "o app lê", "O audie lê");
    assert_eq!(chunk.text(), "O áudi lê");
}

#[test]
fn debug_does_not_print_the_text() {
    let chunk = prepare("segredo", &plain(&[]));
    assert!(!format!("{chunk:?}").contains("segredo"));
}
