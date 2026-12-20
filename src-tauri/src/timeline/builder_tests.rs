use super::*;
use crate::timeline::Edit;

/// A plan with a single chunk covering the whole display text, which has
/// no collapsed whitespace, and the given sentences.
fn plan(display: &str, sentences: &[&str]) -> ReadPlan {
    let mut at = 0;
    let sentences = sentences
        .iter()
        .map(|s| {
            let start = at + display[at..].find(s).expect("sentence in the display");
            at = start + s.len();
            start..at
        })
        .collect();
    ReadPlan {
        display: display.to_string(),
        chunks: vec![ChunkText {
            text: display.to_string(),
            display: 0..display.len(),
            to_display: OffsetMap::identity(display.len()),
        }],
        sentences,
    }
}

/// A run spoken as written.
fn as_written(text: &str, lang: Lang, at: usize) -> (Segment, SpokenRun) {
    (
        Segment {
            text: text.to_string(),
            lang,
        },
        SpokenRun {
            source: at..at + text.len(),
            map: Some(OffsetMap::identity(text.len())),
        },
    )
}

/// A run whose spoken text replaces each `from` of `source` by `to`.
fn expanded(source: &str, lang: Lang, at: usize, swaps: &[(&str, &str)]) -> (Segment, SpokenRun) {
    let mut spoken = String::new();
    let mut edits = Vec::new();
    let mut src_at = 0;
    for (from, to) in swaps {
        let start = src_at + source[src_at..].find(from).expect("swap in the source");
        spoken.push_str(&source[src_at..start]);
        let dst_start = spoken.len();
        spoken.push_str(to);
        edits.push(Edit {
            src: start..start + from.len(),
            dst: dst_start..spoken.len(),
        });
        src_at = start + from.len();
    }
    spoken.push_str(&source[src_at..]);
    let map = OffsetMap::from_edits(source.len(), spoken.len(), edits).unwrap();
    assert!(map.verify(source, &spoken));
    (
        Segment { text: spoken, lang },
        SpokenRun {
            source: at..at + source.len(),
            map: Some(map),
        },
    )
}

struct Fixture {
    plan: ReadPlan,
    index: Utf16Index,
    runs: Vec<Segment>,
    spoken: Vec<SpokenRun>,
    rewritten: bool,
    spoken_from: u32,
}

impl Fixture {
    fn new(plan: ReadPlan, runs: Vec<(Segment, SpokenRun)>) -> Self {
        let index = Utf16Index::new(&plan.display);
        let (runs, spoken) = runs.into_iter().unzip();
        Self {
            plan,
            index,
            runs,
            spoken,
            rewritten: false,
            spoken_from: 0,
        }
    }

    fn builder(&self, read_rate: u32) -> ChunkTimelineBuilder {
        ChunkTimelineBuilder::new(
            PlanChunk {
                plan: &self.plan,
                display_utf16: &self.index,
                index: 0,
                ids: ChunkIds {
                    read_id: 3,
                    document_id: 2,
                    segment: 1,
                    chunk: 4,
                },
                spoken_from: self.spoken_from,
            },
            PreparedSpeech {
                runs: &self.runs,
                spoken: &self.spoken,
                rewritten: self.rewritten,
            },
            read_rate,
        )
    }

    /// The display text of each span.
    fn texts(&self, spans: &[TimedSpan]) -> Vec<String> {
        spans
            .iter()
            .map(|s| {
                let from = s.text_start - self.spoken_from;
                let to = s.text_end - self.spoken_from;
                self.plan.display[self.index.to_byte(from)..self.index.to_byte(to)].to_string()
            })
            .collect()
    }
}

fn times(spans: &[TimedSpan]) -> Vec<(u64, Option<u64>)> {
    spans.iter().map(|s| (s.start, s.end)).collect()
}

fn assert_well_formed(timeline: &ChunkTimeline) {
    for list in [&timeline.words, &timeline.sentences] {
        for s in list.iter() {
            if let Some(end) = s.end {
                assert!(s.start <= end, "{s:?}");
            }
        }
        for pair in list.windows(2) {
            let prev_end = pair[0].end.unwrap_or(pair[0].start);
            assert!(prev_end <= pair[1].start, "{pair:?}");
        }
    }
    for pair in timeline.words.windows(2) {
        assert!(pair[0].text_end <= pair[1].text_start, "{pair:?}");
    }
    let sources: Vec<_> = timeline.words.iter().map(|w| w.source).collect();
    assert!(sources.windows(2).all(|p| p[0] == p[1]), "{sources:?}");
}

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
    assert!(t
        .words
        .iter()
        .all(|w| w.source == TimingSource::Estimated && w.granularity == Granularity::Word));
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
    assert!(t
        .sentences
        .iter()
        .all(|s| s.source == TimingSource::Estimated));
}

#[test]
fn the_estimate_is_monotonic_and_covers_the_audible_stretch() {
    let display = "Olá, tudo bem? Esta é a voz que lê o texto inteiro, devagar.";
    let f = Fixture::new(
        plan(
            display,
            &[
                "Olá, tudo bem?",
                "Esta é a voz que lê o texto inteiro, devagar.",
            ],
        ),
        vec![as_written(display, Lang::PtBr, 0)],
    );
    let rate = 24000;
    let mut audio = vec![0.0f32; 6000];
    audio.extend(std::iter::repeat_n(0.2f32, 60_000));
    audio.extend(vec![0.0f32; 9000]);
    let mut b = f.builder(rate);
    b.on_audio_len(audio.len() as u64, rate);
    let t = b.finish(Some(&audio));
    assert_well_formed(&t);
    assert_eq!(t.words.len(), 13);
    assert_eq!(t.words.first().unwrap().start, 6000);
    assert_eq!(t.words.last().unwrap().end, Some(66_000));
    assert_eq!(t.sentences.len(), 2);
    assert_eq!(t.sentences[0].start, 6000);
    assert_eq!(t.sentences[1].end, Some(66_000));
    // The question mark is a longer pause than the comma.
    let gap = |i: usize| t.words[i + 1].start - t.words[i].end.unwrap();
    assert!(gap(2) > gap(0), "{} {}", gap(2), gap(0));
    assert_eq!(gap(3), 0);
}

#[test]
fn engine_words_without_end_close_at_the_next_start() {
    let display = "Um dois três.";
    let f = Fixture::new(
        plan(display, &[display]),
        vec![as_written(display, Lang::PtBr, 0)],
    );
    // The read runs at 48 kHz, the engine at 24 kHz.
    let mut b = f.builder(48_000);
    b.on_part(0, 0..1, 1000, 24_000);
    for (range, start) in [(0..2, 2400u64), (3..7, 7200), (8..13, 12_000)] {
        b.on_word(EngineWord {
            text: range,
            start,
            end: None,
            sample_rate: 24_000,
        });
    }
    b.on_audio_len(20_000, 24_000);
    let t = b.finish(None);
    assert_well_formed(&t);
    assert_eq!(f.texts(&t.words), ["Um", "dois", "três"]);
    assert_eq!(
        times(&t.words),
        [
            (5800, Some(15_400)),
            (15_400, Some(25_000)),
            (25_000, Some(41_000))
        ]
    );
    assert!(t.words.iter().all(|w| w.source == TimingSource::Engine));
    assert_eq!(times(&t.sentences), [(5800, Some(41_000))]);
    // The chunk ends where its part's audio ends, after the part's base.
    assert_eq!(t.end, Some(41_000));
}

#[test]
fn engine_words_stay_open_until_the_audio_is_known() {
    let display = "Um dois.";
    let f = Fixture::new(
        plan(display, &[display]),
        vec![as_written(display, Lang::PtBr, 0)],
    );
    let mut b = f.builder(24_000);
    b.on_word(EngineWord {
        text: 0..2,
        start: 100,
        end: Some(900),
        sample_rate: 24_000,
    });
    b.on_word(EngineWord {
        text: 3..7,
        start: 1000,
        end: None,
        sample_rate: 24_000,
    });
    let t = b.snapshot();
    assert_eq!(times(&t.words), [(100, Some(900)), (1000, None)]);
    assert_eq!(t.revision, 0);
    assert_eq!(b.snapshot().revision, 1);
}

#[test]
fn joined_parts_move_by_their_placement() {
    let display = "Hello mundo.";
    let f = Fixture::new(
        plan(display, &[display]),
        vec![
            as_written("Hello ", Lang::EnUs, 0),
            as_written("mundo.", Lang::PtBr, 6),
        ],
    );
    let mut b = f.builder(24_000);
    b.on_part(0, 0..1, 0, 24_000);
    b.on_word(EngineWord {
        text: 0..5,
        start: 3000,
        end: Some(8000),
        sample_rate: 24_000,
    });
    b.on_audio_len(12_000, 24_000);
    b.on_part(1, 1..2, 0, 24_000);
    b.on_word(EngineWord {
        text: 0..5,
        start: 4000,
        end: Some(9000),
        sample_rate: 24_000,
    });
    b.on_audio_len(12_000, 24_000);
    // join_parts kept part 0 up to 10000 and cut 1000 of part 1's lead.
    b.place_part(
        0,
        PartPlacement {
            dst_start: 0,
            src_trim: 0,
            len: 10_000,
        },
    );
    b.place_part(
        1,
        PartPlacement {
            dst_start: 9760,
            src_trim: 1000,
            len: 11_000,
        },
    );
    let t = b.finish(None);
    assert_well_formed(&t);
    assert_eq!(f.texts(&t.words), ["Hello", "mundo"]);
    assert_eq!(
        times(&t.words),
        [(3000, Some(8000)), (12_760, Some(17_760))]
    );
    // The joined audio, not the sum of the parts before the join.
    assert_eq!(t.end, Some(20_760));
}

#[test]
fn words_of_a_part_with_several_runs_find_their_run() {
    let display = "Leia o README agora.";
    let f = Fixture::new(
        plan(display, &[display]),
        vec![
            as_written("Leia o ", Lang::PtBr, 0),
            as_written("README", Lang::EnUs, 7),
            expanded(" agora.", Lang::PtBr, 13, &[("agora", "agorinha")]),
        ],
    );
    let mut b = f.builder(24_000);
    b.on_part(0, 0..3, 0, 24_000);
    // The part's text is "Leia o README agorinha.".
    for (range, start) in [(0..4, 0u64), (5..6, 100), (7..13, 200), (14..22, 300)] {
        b.on_word(EngineWord {
            text: range,
            start,
            end: None,
            sample_rate: 24_000,
        });
    }
    b.on_audio_len(500, 24_000);
    let t = b.finish(None);
    assert_eq!(f.texts(&t.words), ["Leia", "o", "README", "agora"]);
    assert!(t.words.iter().all(|w| w.source == TimingSource::Engine));
}

#[test]
fn a_part_without_engine_words_makes_the_chunk_estimated() {
    let display = "Hello mundo.";
    let f = Fixture::new(
        plan(display, &[display]),
        vec![
            as_written("Hello ", Lang::EnUs, 0),
            as_written("mundo.", Lang::PtBr, 6),
        ],
    );
    let mut b = f.builder(24_000);
    b.on_part(0, 0..1, 0, 24_000);
    b.on_word(EngineWord {
        text: 0..5,
        start: 3000,
        end: Some(8000),
        sample_rate: 24_000,
    });
    b.on_audio_len(12_000, 24_000);
    b.on_part(1, 1..2, 12_000, 22_050);
    b.on_audio_len(11_025, 22_050);
    let t = b.finish(None);
    assert_well_formed(&t);
    assert_eq!(f.texts(&t.words), ["Hello", "mundo"]);
    assert!(t.words.iter().all(|w| w.source == TimingSource::Estimated));
    assert_eq!(t.end, Some(24_000));
}

#[test]
fn english_maps_to_blocks_at_the_estimate_level() {
    let display = "In 2026, Dr. Smith paid $3.50.";
    // As written: espeak expands the forms, the tokens keep them whole.
    let f = Fixture::new(
        plan(display, &[display]),
        vec![as_written(display, Lang::EnUs, 0)],
    );
    let t = f.builder(24_000).finish(Some(&vec![0.1; 48_000]));
    assert_well_formed(&t);
    assert_eq!(
        f.texts(&t.words),
        ["In", "2026", "Dr.", "Smith", "paid", "$3.50"]
    );
    // Spelled out before the engine: the spoken words map back to the same
    // blocks.
    let f = Fixture::new(
        plan(display, &[display]),
        vec![expanded(
            display,
            Lang::EnUs,
            0,
            &[
                ("2026", "twenty twenty-six"),
                ("Dr.", "Doctor"),
                ("$3.50", "three dollars fifty"),
            ],
        )],
    );
    let t = f.builder(24_000).finish(Some(&vec![0.1; 48_000]));
    assert_well_formed(&t);
    assert_eq!(
        f.texts(&t.words),
        ["In", "2026", "Dr.", "Smith", "paid", "$3.50"]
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
fn the_final_estimate_puts_a_comma_pause_on_the_silence() {
    let display = "Um, dois três.";
    let f = Fixture::new(
        plan(display, &[display]),
        vec![as_written(display, Lang::PtBr, 0)],
    );
    let mut b = f.builder(24_000);
    b.on_audio_len(24_000, 24_000);
    // A second of voice with a silence from 250 to 400 ms, where the
    // weights put the comma's pause.
    let mut samples = vec![0.2f32; 24_000];
    samples[6000..9600].fill(0.0);
    let t = b.finish(Some(&samples));
    assert_well_formed(&t);
    assert_eq!(f.texts(&t.words), ["Um", "dois", "três"]);
    if estimate::FIT_PAUSES_TO_SILENCES {
        assert_eq!(t.words[0].end, Some(6000));
        assert_eq!(t.words[1].start, 9600);
    }
    assert_eq!(t.words[2].end, Some(24_000));
}

#[test]
fn a_silent_chunk_keeps_the_plain_estimate() {
    let display = "Um, dois.";
    let f = Fixture::new(
        plan(display, &[display]),
        vec![as_written(display, Lang::PtBr, 0)],
    );
    let mut b = f.builder(24_000);
    b.on_audio_len(12_000, 24_000);
    let t = b.finish(Some(&[0.0f32; 12_000]));
    assert_well_formed(&t);
    let words = estimate::spoken_words(display, Lang::PtBr);
    let weights: Vec<(f32, f32)> = words.iter().map(|w| (w.weight, w.pause_after)).collect();
    let plain = estimate::distribute(&weights, 0..12_000);
    assert_eq!(
        times(&t.words),
        plain
            .iter()
            .map(|r| (r.start, Some(r.end)))
            .collect::<Vec<_>>()
    );
}

#[test]
fn while_streaming_the_estimate_follows_the_read_pace() {
    let display = "Um dois três quatro cinco seis sete oito nove.";
    let f = Fixture::new(
        plan(display, &[display]),
        vec![as_written(display, Lang::PtBr, 0)],
    );
    let mut b = f.builder(24_000);
    b.on_audio_len(2400, 24_000);
    let first = b.snapshot();
    // The text's weight at the initial pace, longer than the audio so far.
    let words = estimate::spoken_words(display, Lang::PtBr);
    let weights: Vec<(f32, f32)> = words.iter().map(|w| (w.weight, w.pause_after)).collect();
    let expected = ReadPace::new(1.0, 24_000).expected_samples(estimate::total_weight(&weights));
    assert!(expected > 2400);
    assert_eq!(first.words.last().unwrap().end, Some(expected));
    assert_eq!(first.end, None);
    assert_eq!(first.revision, 0);
    b.on_audio_len(45_600, 24_000);
    let last = b.finish(None);
    assert_eq!(last.revision, 1);
    assert_eq!(last.words.last().unwrap().end, Some(48_000));
    // The next chunk of the read starts from the pace learned here.
    let mut next = f.builder(24_000).with_pace(b.pace());
    let t = next.snapshot();
    assert_eq!(t.words.last().unwrap().end, Some(48_000));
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

#[test]
fn a_streaming_part_keeps_its_last_word_open_until_it_is_over() {
    let display = "Um dois três.";
    let f = Fixture::new(
        plan(display, &[display]),
        vec![as_written(display, Lang::PtBr, 0)],
    );
    let mut b = f.builder(24_000);
    b.on_part(0, 0..1, 0, 24_000);
    for (range, start) in [(0..2, 0u64), (3..7, 4800)] {
        b.on_word(EngineWord {
            text: range,
            start,
            end: None,
            sample_rate: 24_000,
        });
    }
    // The first buffer ends right where "dois" starts.
    b.on_audio_len(4800, 24_000);
    let t = b.snapshot();
    assert_eq!(times(&t.words), [(0, Some(4800)), (4800, None)]);
    b.on_word(EngineWord {
        text: 8..13,
        start: 9600,
        end: None,
        sample_rate: 24_000,
    });
    b.on_audio_len(9600, 24_000);
    let t = b.finish(None);
    assert_eq!(
        times(&t.words),
        [(0, Some(4800)), (4800, Some(9600)), (9600, Some(14_400))]
    );
}

/// The real preprocessing of WP D, normalizer and dictionary included,
/// through the builder: each spelled-out form comes back as one block.
#[test]
fn prepared_chunks_map_back_to_display_blocks() {
    use crate::preprocess::{cancel::CancelToken, pipeline::prepare_chunk};
    use crate::text_rules::TextRules;
    let rules = TextRules::none().normalizing_pt_br(true);
    for (display, blocks) in [
        ("Em 2026 vamos.", vec!["Em", "2026", "vamos"]),
        ("O IBGE divulgou.", vec!["O", "IBGE", "divulgou"]),
    ] {
        let prepared = prepare_chunk(0, display, None, &rules, &CancelToken::new());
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
