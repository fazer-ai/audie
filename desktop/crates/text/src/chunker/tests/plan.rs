//! What every plan holds, and where sentences and clauses are cut.

use super::super::sentences::rules_code;
use super::*;

/// What every plan must hold: each chunk is the collapsed slice of its
/// display range and its map says how, the chunks are the collapsed
/// text in order, each chunk sits inside one sentence (unless short
/// sentences are joined), and the sentences cover the display text with
/// only whitespace between them.
fn assert_plan_holds(plan: &ReadPlan, joined: bool) {
    let d = plan.display.as_str();
    for chunk in &plan.chunks {
        let shown = &d[chunk.display.clone()];
        assert_eq!(words(shown).join(" "), chunk.text, "{shown:?}");
        assert!(
            chunk.to_display.verify(shown, &chunk.text),
            "map of {:?} does not verify against {shown:?}",
            chunk.text
        );
        // Every byte of the chunk maps back inside its display slice, and
        // the whole chunk maps back to all of it.
        assert_eq!(
            chunk.to_display.map_back(0..chunk.text.len()),
            0..shown.len()
        );
    }
    // The chunks cover the display text in order, with only whitespace
    // left out between them.
    let mut at = 0usize;
    for chunk in &plan.chunks {
        assert!(at <= chunk.display.start, "chunks out of order");
        assert!(
            d[at..chunk.display.start].trim().is_empty(),
            "text left out before {:?}",
            chunk.text
        );
        at = chunk.display.end;
    }
    assert!(
        d[at..].trim().is_empty(),
        "text left out after the last chunk"
    );
    let mut at = 0usize;
    for s in &plan.sentences {
        assert!(s.start < s.end, "empty sentence {s:?}");
        assert!(
            d[at..s.start].trim().is_empty(),
            "gap with text before {s:?}: {:?}",
            &d[at..s.start]
        );
        assert_eq!(d[s.clone()].trim(), &d[s.clone()]);
        at = s.end;
    }
    assert!(d[at..].trim().is_empty(), "text after the last sentence");
    if !joined {
        for chunk in &plan.chunks {
            assert!(
                plan.sentences
                    .iter()
                    .any(|s| s.start <= chunk.display.start && chunk.display.end <= s.end),
                "chunk {:?} crosses a sentence",
                chunk.text
            );
        }
    }
}

#[test]
fn speaks_one_sentence_per_chunk() {
    let p = plan("First sentence. Second sentence? Third!", Lang::EnUs);
    assert_eq!(texts(&p), ["First sentence.", "Second sentence?", "Third!"]);
    assert_eq!(sentences(&p), texts(&p));
    assert_plan_holds(&p, false);
}

#[test]
fn keeps_abbreviations_and_numbers_inside_sentences() {
    let p = plan(
        "Dr. Smith paid $3.50 for it! Then he left at 7 p.m. on Jan. 5.",
        Lang::EnUs,
    );
    assert_eq!(
        texts(&p),
        [
            "Dr. Smith paid $3.50 for it!",
            "Then he left at 7 p.m. on Jan. 5."
        ]
    );
    let p = plan(
        "O Dr. Silva chegou às 14h30. Visite fazer.ai hoje. Em 27/11/2026 o IBGE divulgou 3,5% de alta.",
        Lang::PtBr,
    );
    assert_eq!(
        texts(&p),
        [
            "O Dr. Silva chegou às 14h30.",
            "Visite fazer.ai hoje.",
            "Em 27/11/2026 o IBGE divulgou 3,5% de alta."
        ]
    );
    assert_plan_holds(&p, false);
}

#[test]
fn splits_cjk_and_hindi_sentences() {
    assert_eq!(
        texts(&plan("政府宣布了新的经济措施。明年开始实施！", Lang::Zh)),
        ["政府宣布了新的经济措施。", "明年开始实施！"]
    );
    assert_eq!(
        texts(&plan(
            "今日はいい天気ですね。散歩に行きましょう！どこへ？",
            Lang::Ja
        )),
        ["今日はいい天気ですね。", "散歩に行きましょう！", "どこへ？"]
    );
    let hindi = plan("सरकार ने घोषणा की। यह अच्छा है।", Lang::Hi);
    assert_eq!(texts(&hindi), ["सरकार ने घोषणा की।", "यह अच्छा है।"]);
    assert_plan_holds(&hindi, false);
}

#[test]
fn a_paragraph_break_or_a_list_item_ends_a_sentence() {
    let p = plan(
        "Introdução\n\nO texto começa aqui.\n- item um\n- item dois",
        Lang::PtBr,
    );
    assert_eq!(
        texts(&p),
        [
            "Introdução",
            "O texto começa aqui.",
            "- item um",
            "- item dois"
        ]
    );
    // A single line break inside a sentence does not end it, and the
    // chunk maps it back to the display text.
    let d = "uma linha quebrada\nno meio  da frase continua. Outra.";
    let p = plan(d, Lang::PtBr);
    assert_eq!(
        texts(&p),
        ["uma linha quebrada no meio da frase continua.", "Outra."]
    );
    let first = &p.chunks[0];
    assert_eq!(
        &d[first.display.clone()],
        "uma linha quebrada\nno meio  da frase continua."
    );
    let medo = first.text.find("meio").unwrap();
    // "da" sits one byte later in the display, after the double space.
    let da = first.text.find(" da ").unwrap() + 1;
    assert_eq!(first.to_display.map_back(medo..medo + 4), medo..medo + 4);
    assert_eq!(first.to_display.map_back(da..da + 2), da + 1..da + 3);
    assert_plan_holds(&p, false);
}

#[test]
fn long_first_sentence_splits_at_its_last_clause_within_budget() {
    let text = "I am a computer architect and SoC designer, working across architecture, \
                systems, and VLSI design for emerging AI workloads.";
    let p = plan(text, Lang::EnUs);
    let chunks = texts(&p);
    assert!(chunks.len() > 1);
    assert!(chunks[0].chars().count() <= FIRST_CHUNK_MAX_CHARS);
    assert!(chunks[0].ends_with(','), "{:?}", chunks[0]);
    assert_eq!(words(&chunks.join(" ")), words(text));
    // The whole sentence is still one sentence.
    assert_eq!(sentences(&p), [text]);
    assert_plan_holds(&p, false);
}

/// `:;` wins over a later comma inside the budget.
#[test]
fn a_colon_or_semicolon_is_tried_before_a_comma() {
    let text =
        "Ele trouxe tudo: pão, queijo, presunto, frutas, sucos, café e bolo de milho para a festa.";
    let p = plan(text, Lang::PtBr);
    assert_eq!(texts(&p)[0], "Ele trouxe tudo:");
}

#[test]
fn later_chunks_grow_with_the_text_queued_before_them() {
    let text = format!(
        "Hi there. {}",
        "This clause has some words, and so does this one, ".repeat(8) + "the end."
    );
    let p = plan(&text, Lang::EnUs);
    let mut queued = 0;
    for chunk in texts(&p) {
        let len = chunk.chars().count();
        let budget = queued.clamp(FIRST_CHUNK_MAX_CHARS, ChunkLimits::BUFFERED.target);
        assert!(len <= budget, "{chunk:?} over {budget}");
        queued += len;
    }
    assert!(p.chunks.len() > 3);
    assert_plan_holds(&p, false);
}

/// Without the shortened first chunk the budget is the target from the
/// start, so a sentence under it stays whole.
#[test]
fn without_the_short_start_the_budget_is_the_target() {
    let text = "I am a computer architect and SoC designer, working across architecture, \
                systems, and VLSI design for emerging AI workloads.";
    let p = plan_with(
        text,
        &spoken_as_written(Lang::EnUs),
        false,
        ChunkLimits::BUFFERED,
    );
    assert_eq!(
        texts(&p),
        [text.split_whitespace().collect::<Vec<_>>().join(" ")]
    );
}

#[test]
fn does_not_split_inside_numbers_or_times() {
    // Both marks sit inside the first chunk's budget, with no other
    // clause mark before it.
    let text = format!("{}3,5 and 10:30 {}.", "word ".repeat(8), "word ".repeat(15));
    let p = plan(&text, Lang::EnUs);
    // Without a clause boundary the sentence stays whole.
    assert_eq!(p.chunks.len(), 1);
    for chunk in texts(&p) {
        assert!(
            !chunk.ends_with("3,") && !chunk.ends_with("10:"),
            "{chunk:?}"
        );
    }
    assert_plan_holds(&p, false);
}

#[test]
fn splits_cjk_clauses_without_spaces() {
    let text = format!("{}，{}。", "经".repeat(50), "济".repeat(30));
    let p = plan(&text, Lang::Zh);
    assert_eq!(texts(&p)[0], format!("{}，", "经".repeat(50)));
    assert_plan_holds(&p, false);
}

/// No clause boundary: a sentence longer than the hard limit is cut at
/// its last space before it, and no chunk passes the limit in bytes.
#[test]
fn a_sentence_without_clauses_is_cut_at_a_space_before_the_hard_limit() {
    let text = format!("{}fim.", "palavra ".repeat(100));
    for shorten in [true, false] {
        let p = plan_with(
            &text,
            &spoken_as_written(Lang::PtBr),
            shorten,
            ChunkLimits::BUFFERED,
        );
        assert!(p.chunks.len() > 1);
        for chunk in texts(&p) {
            assert!(
                chunk.len() <= ChunkLimits::BUFFERED.hard_limit,
                "{}",
                chunk.len()
            );
            assert!(chunk.starts_with("palavra") || chunk.starts_with("fim"));
        }
        assert_plan_holds(&p, false);
    }
    // Ideographs without any mark are cut at the hard limit, on a
    // character boundary.
    let text = "天".repeat(400);
    let p = plan(&text, Lang::Zh);
    assert!(
        p.chunks
            .iter()
            .all(|c| c.text.len() <= ChunkLimits::BUFFERED.hard_limit)
    );
    assert_plan_holds(&p, false);
}

/// The hard cut never splits a time with its colon, which is no clause
/// boundary, and takes the last space before the limit instead.
#[test]
fn the_hard_cut_keeps_a_time_whole() {
    let text = format!("{}10:30 {}fim.", "word ".repeat(40), "word ".repeat(40));
    for shorten in [true, false] {
        let p = plan_with(
            &text,
            &spoken_as_written(Lang::EnUs),
            shorten,
            ChunkLimits::BUFFERED,
        );
        assert!(
            p.chunks.iter().any(|c| c.text.contains("10:30")),
            "{:?}",
            texts(&p)
        );
        assert!(
            p.chunks
                .iter()
                .all(|c| c.text.len() <= ChunkLimits::BUFFERED.hard_limit)
        );
        assert_plan_holds(&p, false);
    }
}

/// With the limit inside a protected span and no space before it, the
/// cut goes back to just before the span, not past the limit.
#[test]
fn the_hard_cut_backs_off_before_a_protected_span() {
    let text = format!("{}3.5{}", "经".repeat(106), "济".repeat(60));
    assert_eq!(text.find('.'), Some(319));
    let p = plan(&text, Lang::Zh);
    assert_eq!(p.chunks[0].text, "经".repeat(106));
    assert!(p.chunks.iter().any(|c| c.text.contains("3.5")));
    assert!(
        p.chunks
            .iter()
            .all(|c| c.text.len() <= ChunkLimits::BUFFERED.hard_limit)
    );
    assert_plan_holds(&p, false);
}

/// Without spaces, the hard cut never lands inside a time, a number or
/// a dotted token that sits at the limit.
#[test]
fn the_hard_cut_keeps_ascii_tokens_whole_without_spaces() {
    for token in ["10:30", "fazer.ai", "3.5", "1,25"] {
        for shift in 0..token.len() {
            let text = format!(
                "{}{}{token}{}",
                "经".repeat(106),
                "x".repeat(shift),
                "济".repeat(60)
            );
            let p = plan(&text, Lang::Zh);
            assert!(
                p.chunks.iter().any(|c| c.text.contains(token)),
                "{token:?} cut at shift {shift}: {:?}",
                texts(&p)
            );
            assert!(
                p.chunks
                    .iter()
                    .all(|c| c.text.len() <= ChunkLimits::BUFFERED.hard_limit)
            );
            assert_plan_holds(&p, false);
        }
    }
}

/// A clause cut never falls inside a dictionary term, and a sentence
/// boundary inside one is dropped.
#[test]
fn no_cut_inside_a_dictionary_term() {
    let rules = with_dictionary(Lang::PtBr, &["Silva, Souza", "fazer.ai", "Ltda. Brasil"]);
    for pad in 0..40 {
        let text = format!(
            "{}Silva, Souza e a fazer.ai assinaram com a Ltda. Brasil, e o resto segue.",
            "a ".repeat(pad)
        );
        let p = plan_with(&text, &rules, true, ChunkLimits::BUFFERED);
        let chunks = texts(&p);
        for term in ["Silva, Souza", "fazer.ai", "Ltda. Brasil"] {
            assert!(
                chunks.iter().any(|c| c.contains(term)),
                "{term:?} cut at pad {pad}: {chunks:?}"
            );
        }
        assert!(
            sentences(&p).iter().any(|s| s.contains("Ltda. Brasil")),
            "sentence boundary inside a term at pad {pad}: {:?}",
            sentences(&p)
        );
        assert_plan_holds(&p, false);
    }
}

/// In a pt-BR read, a cut never falls inside what the normalizer reads
/// together, such as an abbreviated date.
#[test]
fn no_cut_inside_a_pt_br_protected_span() {
    let rules = pt_br_rules();
    for pad in 0..40 {
        let text = format!(
            "{}Marcamos para 12 de ago. de 2026, às 14h30, a 12,5 km/h de média, e fim.",
            "a ".repeat(pad)
        );
        let p = plan_with(&text, &rules, true, ChunkLimits::BUFFERED);
        let chunks = texts(&p);
        for token in ["12 de ago. de 2026", "às 14h30", "12,5 km/h"] {
            assert!(
                chunks.iter().any(|c| c.contains(token)),
                "{token:?} cut at pad {pad}: {chunks:?}"
            );
        }
        let read: Vec<String> = chunks.iter().map(|c| speak(c, &rules)).collect();
        assert!(
            read.iter()
                .any(|c| c.contains("doze de agosto de dois mil e vinte e seis")),
            "date read apart at pad {pad}: {read:?}"
        );
        assert_plan_holds(&p, false);
    }
}

#[test]
fn empty_or_whitespace_text_yields_no_chunks() {
    for text in ["", "   \n\t "] {
        let p = plan(text, Lang::EnUs);
        assert!(p.chunks.is_empty());
        assert!(p.sentences.is_empty());
        assert_eq!(p.display, text);
    }
}

#[test]
fn short_sentences_join_only_when_asked() {
    let text = "Oi. Tudo bem? Hoje vamos falar de um assunto bem mais longo do que os anteriores, com calma. Fim.";
    let p = plan(text, Lang::PtBr);
    assert_eq!(p.chunks.len(), 4);
    let joined = plan_joined(text, false, ChunkLimits::STREAMING);
    assert_eq!(
        texts(&joined),
        [
            "Oi. Tudo bem? Hoje vamos falar de um assunto bem mais longo do que os anteriores, com calma.",
            "Fim."
        ]
    );
    // The sentences stay apart.
    assert_eq!(joined.sentences.len(), 4);
    assert_plan_holds(&joined, true);
    // Never past the streaming target.
    let many = "Curta. ".repeat(200);
    let joined = plan_joined(&many, false, ChunkLimits::STREAMING);
    assert!(joined.chunks.len() > 1);
    assert!(
        joined
            .chunks
            .iter()
            .all(|c| c.text.len() <= ChunkLimits::STREAMING.target)
    );
    assert_plan_holds(&joined, true);
    // Nor past the hard limit of the chosen limits, nor the budget of
    // the shortened start. Accents take two bytes, so the character
    // budget alone would pass the byte limit.
    let many = "Ação é já. ".repeat(200);
    for (limits, shorten) in [
        (ChunkLimits::BUFFERED, false),
        (ChunkLimits::BUFFERED, true),
        (ChunkLimits::STREAMING, true),
    ] {
        let joined = plan_joined(&many, shorten, limits);
        let mut queued = 0usize;
        for chunk in texts(&joined) {
            assert!(chunk.len() <= limits.hard_limit, "{}", chunk.len());
            let len = chunk.chars().count();
            if shorten {
                let budget = queued.clamp(FIRST_CHUNK_MAX_CHARS, limits.target);
                assert!(len <= budget, "{len} over {budget}");
            }
            queued += len;
        }
        assert!(joined.chunks[0].text.len() > "Ação é já.".len());
        assert_plan_holds(&joined, true);
    }
}

#[test]
fn maps_languages_to_sentence_rules() {
    assert_eq!(rules_code(Lang::EnUs), "en");
    assert_eq!(rules_code(Lang::EnGb), "en");
    assert_eq!(rules_code(Lang::PtBr), "pt");
    assert_eq!(rules_code(Lang::Zh), "zh");
    assert_eq!(rules_code(Lang::Ja), "ja");
    assert_eq!(rules_code(Lang::Hi), "hi");
}

const CORPUS: [(Lang, &str); 8] = [
    (Lang::EnUs, include_str!("../../language/corpus/en.txt")),
    (Lang::Es, include_str!("../../language/corpus/es.txt")),
    (Lang::Fr, include_str!("../../language/corpus/fr.txt")),
    (Lang::Hi, include_str!("../../language/corpus/hi.txt")),
    (Lang::It, include_str!("../../language/corpus/it.txt")),
    (Lang::Ja, include_str!("../../language/corpus/ja.txt")),
    (Lang::PtBr, include_str!("../../language/corpus/pt.txt")),
    (Lang::Zh, include_str!("../../language/corpus/zh.txt")),
];

/// For every text of the corpus, each chunk's display slice maps back
/// to its text, and the sentences cover the display text: as a whole
/// file, line by line, as paragraphs, with every option.
#[test]
fn every_corpus_text_plans_back_to_its_display_text() {
    for (lang, corpus) in CORPUS {
        let languages = if lang == Lang::PtBr {
            ReadLanguages::only(lang)
        } else {
            ReadLanguages::pair(lang, Lang::PtBr)
        };
        let rules = SpeechRules {
            languages,
            normalize: true,
            ..with_dictionary(lang, &["fazer.ai", "Banco Central"])
        };
        let paragraphs = corpus.replace('\n', "\n\n   ");
        let one_line = corpus.replace('\n', " ");
        let mut inputs: Vec<&str> = corpus.lines().collect();
        inputs.extend([corpus, &paragraphs, &one_line]);
        for text in inputs {
            for shorten in [true, false] {
                for (limits, join) in [
                    (ChunkLimits::BUFFERED, false),
                    (ChunkLimits::STREAMING, false),
                    (ChunkLimits::STREAMING, true),
                ] {
                    let options = ChunkOptions {
                        limits,
                        shorten_first_chunk: shorten,
                        join_short_sentences: join,
                    };
                    let p = plan_read(text, &rules, &options);
                    assert_plan_holds(&p, join);
                    assert!(p.chunks.iter().all(|c| c.text.len() <= limits.hard_limit));
                }
            }
        }
    }
}

#[test]
fn a_table_is_cut_only_after_a_row_and_its_first_chunk_has_more_than_the_header() {
    let mut table = "Cidade, Área, População, Escolas;".to_string();
    for i in 0..20 {
        table.push_str(&format!("\nVila Serena {i}, 3{i}, 12.4{i}, 1{i};"));
    }
    table.push_str("\nRio Manso, 455, 27.900, 31.");
    let plan = plan_read(
        &table,
        &SpeechRules::new(ReadLanguages::only(Lang::PtBr)),
        &ChunkOptions::new(ChunkLimits::BUFFERED),
    );
    assert_plan_holds(&plan, false);
    assert!(plan.chunks.len() > 1);
    assert!(plan.chunks[0].text.len() > 200, "{:?}", plan.chunks[0].text);
    for chunk in &plan.chunks {
        assert!(chunk.text.ends_with([';', '.']), "{:?}", chunk.text);
        assert!(chunk.text.len() <= ChunkLimits::BUFFERED.hard_limit);
    }
}
