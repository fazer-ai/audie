//! Where the spoken words land in the display text.

use super::*;

#[test]
fn words_spoken_for_one_display_stretch_become_one_block() {
    let display = "Em 2026 vamos.";
    let f = Fixture::new(
        plan(display, &[display]),
        vec![expanded(
            display,
            Lang::PtBr,
            0,
            &[("2026", "dois mil e vinte e seis")],
        )],
    );
    let mut b = f.builder(24000);
    b.on_audio_len(10_000, 24000);
    let t = b.finish(None);
    assert_well_formed(&t);
    assert_eq!(t.fallback, None);
    assert_eq!(f.texts(&t.words), ["Em", "2026", "vamos"]);
    // Em (1.6), the six words of 2026 (2.2+1.9+1.3+3.5+1.3+2.2) and vamos
    // (3.5), syllables plus letters, over 10000.
    assert_eq!(
        times(&t.words),
        [(0, Some(914)), (914, Some(8000)), (8000, Some(10_000))]
    );
    assert!(
        t.words
            .iter()
            .all(|w| w.source == TimingSource::Estimated && w.granularity == Granularity::Word)
    );
    assert_eq!(f.texts(&t.sentences), [display]);
    assert_eq!(times(&t.sentences), [(0, Some(10_000))]);
    assert_eq!(t.end, Some(10_000));
    assert_eq!((t.read_id, t.document_id, t.segment, t.chunk), (3, 2, 1, 4));
}

#[test]
fn the_dictionary_and_the_normalizer_give_blocks() {
    let display = "O IBGE e a fazer.ai às 14h30.";
    let f = Fixture::new(
        plan(display, &[display]),
        vec![expanded(
            display,
            Lang::PtBr,
            0,
            &[
                ("IBGE", "í bê gê é"),
                ("fazer.ai", "fazer ponto ei ai"),
                ("às 14h30", "às quatorze e trinta"),
            ],
        )],
    );
    let t = f.builder(24000).finish(Some(&vec![0.1; 24000]));
    assert_well_formed(&t);
    assert_eq!(
        f.texts(&t.words),
        ["O", "IBGE", "e", "a", "fazer.ai", "às 14h30"]
    );
}

#[test]
fn llm_rewrite_keeps_sentences_without_words() {
    let display = "Primeira frase curta. Segunda frase bem mais longa que a outra.";
    let mut f = Fixture::new(
        plan(
            display,
            &[
                "Primeira frase curta.",
                "Segunda frase bem mais longa que a outra.",
            ],
        ),
        vec![as_written("Texto reescrito pelo modelo.", Lang::PtBr, 0)],
    );
    f.spoken[0].map = None;
    f.rewritten = true;
    let mut b = f.builder(24000);
    b.on_audio_len(48_000, 24000);
    let t = b.finish(None);
    assert_well_formed(&t);
    assert_eq!(t.fallback, Some(FallbackReason::LlmRewrite));
    assert!(t.words.is_empty());
    assert_eq!(
        f.texts(&t.sentences),
        [
            "Primeira frase curta.",
            "Segunda frase bem mais longa que a outra."
        ]
    );
    // Proportional to the weight of the original text of each sentence.
    let weight = |text: &str| {
        let words = estimate::spoken_words(text, Lang::PtBr);
        let w: Vec<(f32, f32)> = words.iter().map(|w| (w.weight, w.pause_after)).collect();
        estimate::total_weight(&w)
    };
    let (a, b2) = (
        weight("Primeira frase curta."),
        weight("Segunda frase bem mais longa que a outra."),
    );
    let first = t.sentences[0].end.unwrap();
    assert_eq!(t.sentences[0].start, 0);
    assert_eq!(t.sentences[1].end, Some(48_000));
    assert!(
        (first as f64 - 48_000.0 * a / (a + b2)).abs() < 2.0,
        "{first}"
    );
    assert!(
        t.sentences
            .iter()
            .all(|s| s.source == TimingSource::Estimated)
    );
}

#[test]
fn a_restart_shifts_every_text_position() {
    let display = "Três quatro.";
    let mut f = Fixture::new(
        plan(display, &[display]),
        vec![as_written(display, Lang::PtBr, 0)],
    );
    f.spoken_from = 9;
    let t = f.builder(24_000).finish(Some(&vec![0.1; 24_000]));
    assert_eq!(f.texts(&t.words), ["Três", "quatro"]);
    assert_eq!(t.text_start, 9);
    assert_eq!(t.text_end, 9 + 12);
    assert_eq!(t.words[0].text_start, 9);
    assert_eq!(t.sentences[0].text_start, 9);
}

#[test]
fn a_chunk_in_the_middle_of_the_display_uses_its_slice() {
    // The chunker collapsed the double space: C is "Dois  três." with one
    // space, and the second chunk starts at byte 4 of the display.
    let display = "Um. Dois  três.";
    let chunk_text = "Dois três.";
    let to_display = OffsetMap::from_edits(
        12,
        11,
        vec![Edit {
            src: 4..6,
            dst: 4..5,
        }],
    )
    .unwrap();
    let plan = ReadPlan {
        display: display.into(),
        chunks: vec![
            ChunkText {
                text: "Um.".into(),
                display: 0..3,
                to_display: OffsetMap::identity(3),
            },
            ChunkText {
                text: chunk_text.into(),
                display: 4..16,
                to_display,
            },
        ],
        sentences: vec![0..3, 4..16],
    };
    let index = Utf16Index::new(display);
    let (runs, spoken): (Vec<_>, Vec<_>) = vec![as_written(chunk_text, Lang::PtBr, 0)]
        .into_iter()
        .unzip();
    let mut b = ChunkTimelineBuilder::new(
        PlanChunk {
            plan: &plan,
            display_utf16: &index,
            index: 1,
            ids: ChunkIds::default(),
            spoken_from: 0,
        },
        PreparedSpeech {
            runs: &runs,
            spoken: &spoken,
            rewritten: false,
        },
        24_000,
    );
    let t = b.finish(Some(&vec![0.1; 24_000]));
    let slice = |s: &TimedSpan| &display[index.to_byte(s.text_start)..index.to_byte(s.text_end)];
    let words: Vec<&str> = t.words.iter().map(slice).collect();
    assert_eq!(words, ["Dois", "três"]);
    assert_eq!((t.text_start, t.text_end), (4, 15));
    assert_eq!(t.sentences.len(), 1);
    assert_eq!(slice(&t.sentences[0]), "Dois  três.");
}

#[test]
fn a_chunk_without_words_has_no_text() {
    let display = "…";
    let f = Fixture::new(
        plan(display, &[display]),
        vec![as_written(display, Lang::PtBr, 0)],
    );
    let mut b = f.builder(24_000);
    let t = b.snapshot();
    assert_eq!(t.fallback, Some(FallbackReason::NoText));
    assert!(t.words.is_empty());
    assert_eq!(times(&t.sentences), [(0, None)]);
}

#[test]
fn a_chunk_no_run_of_which_maps_is_a_mismatch() {
    let display = "Um dois.";
    let mut f = Fixture::new(
        plan(display, &[display]),
        vec![as_written(display, Lang::PtBr, 0)],
    );
    f.spoken[0].map = None;
    let mut b = f.builder(24_000);
    b.on_audio_len(1000, 24_000);
    let t = b.finish(None);
    assert_eq!(t.fallback, Some(FallbackReason::MapMismatch));
    assert!(t.words.is_empty());
    assert_eq!(times(&t.sentences), [(0, Some(1000))]);
}

#[test]
fn a_run_without_map_is_one_block() {
    let display = "Um dois três.";
    let mut f = Fixture::new(
        plan(display, &[display]),
        vec![
            as_written("Um ", Lang::PtBr, 0),
            as_written("dois três.", Lang::PtBr, 3),
        ],
    );
    f.spoken[1].map = None;
    let t = f.builder(24_000).finish(Some(&vec![0.1; 24_000]));
    assert_eq!(t.fallback, None);
    assert_eq!(f.texts(&t.words), ["Um", "dois três."]);
}

#[test]
fn utf16_positions_count_surrogate_pairs() {
    let display = "Olá 👋 mundo.";
    let f = Fixture::new(
        plan(display, &[display]),
        vec![as_written(display, Lang::PtBr, 0)],
    );
    let t = f.builder(24_000).finish(Some(&vec![0.1; 24_000]));
    assert_eq!(f.texts(&t.words), ["Olá", "mundo"]);
    // "Olá " is 4 units, the emoji 2, the space 1.
    assert_eq!(t.words[1].text_start, 7);
}

/// The real preparation, normalizer included, through the builder: each
/// spelled-out form comes back as one block.
#[test]
fn prepared_chunks_map_back_to_display_blocks() {
    for (display, blocks) in [
        ("Em 2026 vamos.", vec!["Em", "2026", "vamos"]),
        ("O IBGE divulgou.", vec!["O", "IBGE", "divulgou"]),
    ] {
        let rules = SpeechRules {
            normalize: true,
            ..SpeechRules::new(ReadLanguages::only(Lang::PtBr))
        };
        let prepared = ChunkPreparer::new(rules).prepare(0, display);
        assert!(!prepared.rewritten);
        let plan = plan(display, &[display]);
        let index = Utf16Index::new(display);
        let mut b = ChunkTimelineBuilder::new(
            PlanChunk {
                plan: &plan,
                display_utf16: &index,
                index: 0,
                ids: ChunkIds::default(),
                spoken_from: 0,
            },
            PreparedSpeech::from(&prepared),
            24_000,
        );
        let t = b.finish(Some(&vec![0.1; 48_000]));
        assert_well_formed(&t);
        assert_eq!(t.fallback, None, "{display}");
        let words: Vec<&str> = t
            .words
            .iter()
            .map(|w| &display[index.to_byte(w.text_start)..index.to_byte(w.text_end)])
            .collect();
        assert_eq!(words, blocks, "{display} spoken as {:?}", prepared.text());
    }
}
