use super::detect::{LONG_SENTENCE_WORDS, MIN_WORDS};
use super::ranges::sentence_ranges;
use super::words::word_count;
use super::{Lang, ReadLanguages, Segment, Segmenter, certain_language};

fn segments(text: &str, languages: &ReadLanguages) -> Vec<Segment> {
    Segmenter::new(*languages).split(text)
}

fn run(lang: Lang, t: &str) -> Segment {
    Segment {
        text: t.into(),
        lang,
    }
}

const PT_EN: ReadLanguages = ReadLanguages {
    primary: Lang::PtBr,
    secondary: Some(Lang::EnUs),
};

#[test]
fn tags_and_voices() {
    for lang in Lang::ALL {
        assert_eq!(Lang::from_tag(lang.tag()), Some(lang));
    }
    assert_eq!(Lang::from_tag("pt_BR"), Some(Lang::PtBr));
    assert_eq!(Lang::from_tag("pt-PT"), Some(Lang::PtBr));
    assert_eq!(Lang::from_tag("en"), Some(Lang::EnUs));
    assert_eq!(Lang::from_tag("en_GB"), Some(Lang::EnGb));
    assert_eq!(Lang::from_tag("zh-Hans-CN"), Some(Lang::Zh));
    assert_eq!(Lang::from_tag("yue-HK"), Some(Lang::Zh));
    assert_eq!(Lang::from_tag("de-DE"), None);
    assert_eq!(Lang::of_kokoro_voice("pf_dora"), Some(Lang::PtBr));
    assert_eq!(Lang::of_kokoro_voice("pm_rafael"), Some(Lang::PtBr));
    assert_eq!(Lang::of_kokoro_voice("bm_george"), Some(Lang::EnGb));
    assert_eq!(Lang::of_kokoro_voice("zf_xiaobei"), Some(Lang::Zh));
    assert_eq!(Lang::of_kokoro_voice("ryan"), None);
    assert_eq!(serde_json::to_string(&Lang::PtBr).unwrap(), "\"pt-BR\"");
}

/// The espeak-ng voice of each Kokoro voice, as the engine names them.
#[test]
fn kokoro_voices_have_the_espeak_voice_of_their_language() {
    for (voice, espeak) in [
        ("af_heart", "en-us"),
        ("bf_emma", "en-gb"),
        ("ef_dora", "es"),
        ("ff_siwis", "fr"),
        ("hf_alpha", "hi"),
        ("if_sara", "it"),
        ("jf_alpha", "ja"),
        ("pf_dora", "pt-br"),
        ("zf_xiaobei", "cmn"),
    ] {
        let lang = Lang::of_kokoro_voice(voice).unwrap();
        assert_eq!(lang.espeak(), espeak, "{voice}");
    }
}

#[test]
fn voices_are_grouped_by_language() {
    let voices = ["pf_dora", "af_heart", "pm_alex", "ryan"];
    let groups = super::group_voices(voices.map(|v| (Lang::of_kokoro_voice(v), v)));
    assert_eq!(groups.len(), Lang::ALL.len());
    assert_eq!(groups[0], (Lang::PtBr, vec!["pf_dora", "pm_alex"]));
    assert_eq!(groups[1], (Lang::EnUs, vec!["af_heart"]));
    assert!(groups[2].1.is_empty());
}

#[test]
fn a_sentence_in_the_second_language() {
    let text = "Você já confirmou a sua presença? The meeting starts at half past two, so please don't be late.";
    assert_eq!(
        segments(text, &PT_EN),
        vec![
            run(Lang::PtBr, "Você já confirmou a sua presença? "),
            run(
                Lang::EnUs,
                "The meeting starts at half past two, so please don't be late."
            ),
        ]
    );
}

/// The same text with the languages the other way round: the runs do
/// not depend on which language is the main one.
#[test]
fn the_main_language_can_be_either() {
    let en_pt = ReadLanguages::pair(Lang::EnUs, Lang::PtBr);
    let text = "Você já confirmou a sua presença? The meeting starts at half past two, so please don't be late.";
    assert_eq!(segments(text, &en_pt), segments(text, &PT_EN));
}

#[test]
fn a_clause_and_a_quote_in_the_second_language() {
    let text = "Ela escreveu no grupo: thank you so much for everything, e saiu da reunião.";
    assert_eq!(
        segments(text, &PT_EN),
        vec![
            run(Lang::PtBr, "Ela escreveu no grupo: "),
            run(Lang::EnUs, "thank you so much for everything"),
            run(Lang::PtBr, ", e saiu da reunião."),
        ]
    );
    let text = "O lema dele (and it still is) era “keep it simple, stupid”, segundo a Ana.";
    assert_eq!(
        segments(text, &PT_EN),
        vec![
            run(Lang::PtBr, "O lema dele ("),
            run(Lang::EnUs, "and it still is"),
            run(Lang::PtBr, ") era “"),
            run(Lang::EnUs, "keep it simple, stupid"),
            run(Lang::PtBr, "”, segundo a Ana."),
        ]
    );
}

#[test]
fn a_single_foreign_word_never_switches() {
    for text in [
        "O app usa Machine Learning para tudo.",
        "Fiz o deploy e mandei o pull request.",
        "Ver no GitHub",
    ] {
        assert_eq!(
            segments(text, &PT_EN),
            vec![run(Lang::PtBr, text)],
            "{text}"
        );
    }
}

/// A short or doubtful sentence keeps the language of the one before.
#[test]
fn a_short_sentence_keeps_the_language_before_it() {
    let text = "The meeting starts at half past two, please be on time. Ok. Thanks!";
    assert!(segments(text, &PT_EN).iter().all(|s| s.lang == Lang::EnUs));
    // The first sentence, when short, is in the main language.
    assert_eq!(segments("Ok.", &PT_EN), vec![run(Lang::PtBr, "Ok.")]);
}

/// A Latin acronym inside Japanese prose does not make it English.
#[test]
fn an_acronym_does_not_override_the_script() {
    let ja_en = ReadLanguages::pair(Lang::Ja, Lang::EnUs);
    let text = "私たちは毎日 IT を使って仕事をしています。";
    assert_eq!(segments(text, &ja_en), vec![run(Lang::Ja, text)]);
    let en_ja = ReadLanguages::pair(Lang::EnUs, Lang::Ja);
    assert_eq!(segments(text, &en_ja), vec![run(Lang::Ja, text)]);
    // Nor inside a quoted passage of an English sentence.
    let en_hi = ReadLanguages::pair(Lang::EnUs, Lang::Hi);
    let text =
        "He wrote to the whole team: \"हम कल IT विभाग के साथ बैठक करेंगे\", and left the office early.";
    assert!(
        segments(text, &en_hi).iter().any(|r| r.lang == Lang::Hi),
        "{:?}",
        segments(text, &en_hi)
    );
}

/// A chunk that starts with a short sentence keeps the language of the
/// chunk before it.
#[test]
fn a_chunk_continues_the_language_of_the_one_before() {
    let pt_en = Segmenter::new(PT_EN);
    let (runs, last) = pt_en.split_after(
        "Você confirmou? Please make sure you are on time for the meeting.",
        Lang::PtBr,
    );
    assert_eq!(runs.last().unwrap().lang, Lang::EnUs);
    assert_eq!(last, Lang::EnUs);
    let (runs, _) = pt_en.split_after("Thanks.", last);
    assert_eq!(runs, vec![run(Lang::EnUs, "Thanks.")]);
    let (runs, _) = pt_en.split_after("Thanks.", Lang::PtBr);
    assert_eq!(runs, vec![run(Lang::PtBr, "Thanks.")]);
}

#[test]
fn one_language_or_two_englishes_read_whole() {
    let text = "Você já confirmou a sua presença? The meeting starts at half past two.";
    assert_eq!(
        segments(text, &ReadLanguages::only(Lang::PtBr)),
        vec![run(Lang::PtBr, text)]
    );
    let text = "The colour is grey. The color is gray.";
    assert_eq!(
        segments(text, &ReadLanguages::pair(Lang::EnUs, Lang::EnGb)),
        vec![run(Lang::EnUs, text)]
    );
}

#[test]
fn spaceless_scripts_count_two_characters_a_word() {
    assert_eq!(word_count("今日はいい天気"), 4);
    assert_eq!(word_count("I am here"), 3);
    let ja_en = ReadLanguages::pair(Lang::Ja, Lang::EnUs);
    let text =
        "明日の会議は十時半に大会議室で始まります。Please bring the printed report with you.";
    assert_eq!(
        segments(text, &ja_en),
        vec![
            run(Lang::Ja, "明日の会議は十時半に大会議室で始まります。"),
            run(Lang::EnUs, "Please bring the printed report with you."),
        ]
    );
}

#[test]
fn the_runs_give_back_the_text() {
    for text in [
        "",
        "   ",
        "Oi. Hello there, my friend! Tudo bem? Yes, I am fine, thank you very much.\nE você?",
        "Versão 2.0 do fazer.ai audie. Read the release notes before you update.",
        "Ela disse \"I will be there at nine o'clock\" e desligou.",
    ] {
        let joined: String = segments(text, &PT_EN).into_iter().map(|s| s.text).collect();
        assert_eq!(joined, text);
    }
}

/// The sentences of a language's corpus with enough words to judge.
fn corpus(lang: Lang) -> Vec<&'static str> {
    let text = match lang {
        Lang::EnUs | Lang::EnGb => include_str!("corpus/en.txt"),
        Lang::Es => include_str!("corpus/es.txt"),
        Lang::Fr => include_str!("corpus/fr.txt"),
        Lang::Hi => include_str!("corpus/hi.txt"),
        Lang::It => include_str!("corpus/it.txt"),
        Lang::Ja => include_str!("corpus/ja.txt"),
        Lang::PtBr => include_str!("corpus/pt.txt"),
        Lang::Zh => include_str!("corpus/zh.txt"),
    };
    text.lines()
        .flat_map(|line| {
            sentence_ranges(line)
                .into_iter()
                .map(move |range| line[range].trim())
        })
        .filter(|s| word_count(s) >= MIN_WORDS)
        .collect()
}

/// For every pair of languages, either way round, on the corpus
/// sentences: how many in the main language come out with any run in
/// the second one (a false switch), and how many in the second language
/// with [`LONG_SENTENCE_WORDS`] words or more, read on their own,
/// come out with any run in the main one (a miss). A shorter sentence in
/// the second language read on its own is doubtful by design and stays
/// in the main language, so it is counted apart and not held to the bar.
#[test]
fn error_rate_per_pair_on_the_corpus() {
    let langs = [
        Lang::PtBr,
        Lang::EnUs,
        Lang::Es,
        Lang::Fr,
        Lang::It,
        Lang::Hi,
        Lang::Ja,
        Lang::Zh,
    ];
    let mut report = Vec::new();
    let mut worst = 0.0f64;
    for primary in langs {
        for secondary in langs {
            if primary == secondary {
                continue;
            }
            let segmenter = Segmenter::new(ReadLanguages::pair(primary, secondary));
            let wrong = |expected: Lang, line: &str| {
                segmenter.split(line).iter().any(|s| s.lang != expected)
            };
            let main = corpus(primary);
            let switched: Vec<&str> = main.iter().copied().filter(|l| wrong(primary, l)).collect();
            let (long, short): (Vec<&str>, Vec<&str>) = corpus(secondary)
                .into_iter()
                .partition(|l| word_count(l) >= LONG_SENTENCE_WORDS);
            let missed: Vec<&str> = long
                .iter()
                .copied()
                .filter(|l| wrong(secondary, l))
                .collect();
            let short_missed = short.iter().filter(|l| wrong(secondary, l)).count();
            let switch_rate = switched.len() as f64 / main.len() as f64;
            let miss_rate = missed.len() as f64 / long.len().max(1) as f64;
            worst = worst.max(switch_rate).max(miss_rate);
            report.push(format!(
                "{}+{}: false switch {:.1}% ({}/{}), miss {:.1}% ({}/{}), short sentences kept in the main language {}/{} {:?} {:?}",
                primary.tag(),
                secondary.tag(),
                switch_rate * 100.0,
                switched.len(),
                main.len(),
                miss_rate * 100.0,
                missed.len(),
                long.len(),
                short_missed,
                short.len(),
                switched.iter().take(2).collect::<Vec<_>>(),
                missed.iter().take(2).collect::<Vec<_>>(),
            ));
        }
    }
    println!("{}", report.join("\n"));
    assert!(worst <= 0.05, "a pair over 5%:\n{}", report.join("\n"));
}

#[test]
fn debug_does_not_print_the_text() {
    assert_eq!(
        format!("{:?}", run(Lang::PtBr, "segredo")),
        "Segment { text: <7 bytes>, lang: PtBr }"
    );
}

/// Words only one of the two languages has decide before the detector, which
/// foreign names pull the other way.
#[test]
fn function_words_outweigh_foreign_names() {
    let pt_en = Segmenter::new(PT_EN);
    for (text, previous, lang) in [
        (
            "Para o Google Cloud Platform Dashboard Machine Learning Engineer.",
            Lang::EnUs,
            Lang::PtBr,
        ),
        (
            "Para o Google Cloud Platform Dashboard Machine Learning Engineer.",
            Lang::PtBr,
            Lang::PtBr,
        ),
        (
            "The Ministério Fazenda Planejamento Orçamento Gestão Brasil.",
            Lang::PtBr,
            Lang::EnUs,
        ),
    ] {
        assert_eq!(pt_en.split_after(text, previous).1, lang, "{text}");
    }
}

#[test]
fn a_language_is_certain_only_when_the_text_leaves_no_doubt() {
    for (text, lang) in [
        (
            "Tell Sam the demo is at three thirty and bring the new badge.",
            Some(Lang::EnUs),
        ),
        (
            "Avise o Sam que a demo é às três e meia e traga o crachá novo.",
            Some(Lang::PtBr),
        ),
        ("Send the invitation to Fernando and CC Júlia.", None),
        ("Combinado.", None),
        ("", None),
    ] {
        assert_eq!(certain_language(text), lang, "{text}");
    }
}
