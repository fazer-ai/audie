//! What is never cut in two, and the size of the chunks.

use super::*;

/// The chunker must not cut inside a dictionary term or a dotted token
/// (domain, acronym, decimal), or the dictionary never sees the term
/// whole. Each token is tried at every offset around the first chunk's
/// target, where the clause splitter looks for a boundary.
#[test]
fn chunks_keep_dictionary_terms_and_dotted_tokens_whole() {
    let rules = with_dictionary(Lang::EnUs, &["Dr. Silva", "fazer.ai"]);
    for token in ["fazer.ai", "U.S.A", "3.5", "e.g", "Dr. Silva"] {
        for pad in 20..110 {
            let text = format!(
                "{} {token} {}",
                "palavra ".repeat(pad / 8) + &"a".repeat(pad % 8),
                "e depois mais texto para ler em voz alta, com calma. ".repeat(6)
            );
            for shorten in [true, false] {
                let chunks = plan_chunks(&text, shorten, ChunkLimits::BUFFERED, &rules);
                assert!(
                    chunks.iter().any(|c| c.contains(token)),
                    "{token:?} split at pad {pad}: {chunks:?}"
                );
                assert_eq!(words(&chunks.join(" ")), words(&text));
            }
        }
    }
}

/// A long segment with no earlier break is cut at the hard limit. With
/// the dot of `2.0`, or a dictionary term, right at that byte, the cut
/// must move past the protected span instead of splitting it.
#[test]
fn hard_limit_cut_moves_past_a_protected_span() {
    let rules = with_dictionary(Lang::EnUs, &["C++Builder"]);
    let decimal = format!("{}2.0{}", "a".repeat(319), "b".repeat(60));
    assert_eq!(decimal.find('.'), Some(320));
    let term = format!("{}-C++Builder-{}", "a".repeat(317), "b".repeat(60));
    assert_eq!(term.find('C'), Some(318));
    for (text, token) in [(&decimal, "2.0"), (&term, "C++Builder")] {
        for shorten in [true, false] {
            let chunks = plan_chunks(text, shorten, ChunkLimits::BUFFERED, &rules);
            assert!(
                chunks.iter().any(|c| c.contains(token)),
                "{token:?} split: {chunks:?}"
            );
            assert_eq!(chunks.concat(), *text);
        }
    }
}

/// In a pt-BR read, what the normalizer reads together never straddles
/// two chunks: currency and amount, number and unit, the word that
/// makes an hour a clock time, a number and the noun it agrees with.
#[test]
fn pt_br_chunks_keep_normalization_spans_whole() {
    let cases = [
        ("R$ 10", "dez reais"),
        ("R$ -10,50", "menos dez reais e cinquenta centavos"),
        ("12,5 km/h", "doze vírgula cinco quilômetros por hora"),
        ("4 x 5 m", "quatro por cinco metros"),
        ("às 14h30", "às catorze e trinta"),
        ("das 9h", "das nove horas"),
        ("2 pessoas", "duas pessoas"),
        (
            "12 de ago. de 2026",
            "doze de agosto de dois mil e vinte e seis",
        ),
    ];
    let rules = pt_br_rules();
    for (token, spoken) in cases {
        for pad in 150..165 {
            let text = format!("{}{token} e fim.", "a ".repeat(pad));
            for shorten in [true, false] {
                let chunks = plan_chunks(&text, shorten, ChunkLimits::BUFFERED, &rules);
                assert!(
                    chunks.iter().any(|c| c.contains(token)),
                    "{token:?} split at pad {pad}: {chunks:?}"
                );
                let read: Vec<String> = chunks.iter().map(|c| speak(c, &rules)).collect();
                assert!(
                    read.iter().any(|c| c.contains(spoken)),
                    "{token:?} read apart at pad {pad}: {read:?}"
                );
            }
        }
    }
    // A version and the word that marks it stay together at either side
    // of the cut point (the space after "Version" at byte 319 or 321).
    for pad in [156, 157] {
        let text = format!(
            "{}Version 1.250 is ready. {}",
            "a ".repeat(pad),
            "x ".repeat(20)
        );
        let chunks = plan_chunks(&text, false, ChunkLimits::BUFFERED, &rules);
        let read: Vec<String> = chunks.iter().map(|c| speak(c, &rules)).collect();
        assert!(
            read.iter().any(|c| c.contains("Version 1.250 is ready.")),
            "version split at pad {pad}: {read:?}"
        );
    }
    // Without pt-BR the same text may be cut anywhere a space allows:
    // here at the last space before the hard limit, after "R$".
    let text = format!("{}aa R$ 10 e fim.", "a ".repeat(157));
    let plain = plan_chunks(
        &text,
        false,
        ChunkLimits::BUFFERED,
        &spoken_as_written(Lang::EnUs),
    );
    assert!(plain.iter().any(|c| c.ends_with("R$")), "{plain:?}");
    let read = plan_chunks(&text, false, ChunkLimits::BUFFERED, &rules);
    assert!(read.iter().any(|c| c.contains("R$ 10")), "{read:?}");
}

/// Ten thousand amounts give ten thousand protected spans. Finding the
/// span at a cut point is a binary search, and the span patterns avoid
/// the slow Unicode word boundary, so splitting grows linearly with the
/// selection: ten times the text takes about ten times as long, not a
/// hundred. Every amount is still read whole.
#[test]
fn many_protected_spans_split_in_linear_time() {
    let rules = pt_br_rules();
    let split = |n: usize| {
        let text = "O preço é R$ 10 por item. ".repeat(n);
        let started = std::time::Instant::now();
        let chunks = plan_chunks(&text, true, ChunkLimits::BUFFERED, &rules);
        (started.elapsed(), chunks)
    };
    split(10); // compile the patterns outside the measurement
    // The fastest of three runs: a loaded machine slows some of them.
    let fastest = |n: usize| {
        (0..3)
            .map(|_| split(n))
            .min_by_key(|(took, _)| *took)
            .unwrap()
    };
    let (small, _) = fastest(1_000);
    let (large, chunks) = fastest(10_000);
    assert!(
        large < small * 60 && large < std::time::Duration::from_secs(2),
        "1,000 amounts took {small:?}, 10,000 took {large:?}"
    );
    let rules = pt_br_rules();
    let read = chunks
        .iter()
        .map(|c| speak(c, &rules))
        .collect::<Vec<_>>()
        .join(" ");
    assert_eq!(
        read.matches("O preço é dez reais por item.").count(),
        10_000
    );
}

/// Dotted tokens with several dots (`1.2.3`) give overlapping spans
/// (`1.2` and `2.3`). With the first dot at the hard limit, the cut must
/// clear the whole token, not stop at the end of the first span.
#[test]
fn hard_limit_cut_clears_overlapping_protected_spans() {
    for token in ["1.2.3", "a.b.c.d", "1.2.3.4.5"] {
        let text = format!("{}{token}{}", "x".repeat(319), "b".repeat(60));
        assert_eq!(text.find('.'), Some(320));
        for shorten in [true, false] {
            let chunks = plan_chunks(
                &text,
                shorten,
                ChunkLimits::BUFFERED,
                &spoken_as_written(Lang::EnUs),
            );
            assert!(
                chunks.iter().any(|c| c.contains(token)),
                "{token:?} split: {chunks:?}"
            );
            assert_eq!(chunks.concat(), text);
        }
    }
}

/// One sentence per chunk, however short.
#[test]
fn keeps_sentence_boundaries_for_short_text() {
    let chunks = playback_chunks("First sentence. Second sentence?", true);
    assert_eq!(chunks, vec!["First sentence.", "Second sentence?"]);
}

#[test]
fn splits_long_text_without_empty_chunks() {
    let text = "This is a long sentence with several clauses, and it keeps going so we can force a split point near punctuation. \
        Here is another sentence with enough additional words to exceed the hard limit while still keeping punctuation intact.";
    let chunks = playback_chunks(&text.repeat(8), true);
    assert!(!chunks.is_empty());
    assert!(chunks.iter().all(|chunk| !chunk.trim().is_empty()));
}

#[test]
fn does_not_use_decimal_or_comma_between_digits_as_chunk_boundary() {
    let decimal_text = format!("{}2.0 {}", "word ".repeat(40), "word ".repeat(40));
    let decimal_chunks = playback_chunks(&decimal_text, true);
    for pair in decimal_chunks.windows(2) {
        assert!(!(pair[0].trim_end().ends_with("2.") && pair[1].trim_start().starts_with('0')));
    }

    let comma_text = format!("{}1,000 {}", "word ".repeat(40), "word ".repeat(40));
    let comma_chunks = playback_chunks(&comma_text, true);
    for pair in comma_chunks.windows(2) {
        assert!(!(pair[0].trim_end().ends_with("1,") && pair[1].trim_start().starts_with("000")));
    }
}

/// The first chunk never passes the byte limit of a chunk: a long run
/// of ideographs before the first pause falls back to the size target.
#[test]
fn first_chunk_pause_stays_within_the_byte_limit() {
    let text = format!("{}。それから散歩に行きました。", "天".repeat(110));
    let first_sentence = format!("{}。", "天".repeat(110));
    assert!(first_sentence.len() > ChunkLimits::BUFFERED.hard_limit);
    let chunks = playback_chunks(&text, true);
    assert_ne!(chunks[0], first_sentence);
}

/// A dictionary term with a full-width mark inside is never cut there.
#[test]
fn dictionary_terms_keep_their_cjk_marks() {
    let rules = with_dictionary(Lang::EnUs, &["公园散步，然后"]);
    let text = "我们今天下午去了 公园散步，然后 在湖边吃了午饭。晚上我们一起看了电影。";
    let chunks = plan_chunks(text, true, ChunkLimits::BUFFERED, &rules);
    assert!(
        chunks.iter().any(|c| c.contains("公园散步，然后")),
        "{chunks:?}"
    );
}

#[test]
fn first_chunk_splits_at_clause_boundary_not_mid_word() {
    // First sentence is 171 chars, well over FIRST_CHUNK_MAX_CHARS (60).
    // The chunker should split at the closing paren (a strong boundary)
    // rather than at a mid-sentence word boundary.
    let text = "William Jefferson Clinton (né Blythe III; born August 19, 1946) \
        is an American politician and lawyer who served as the 42nd president \
        of the United States from 1993 to 2001. A member of the Democratic \
        Party, he previously served as the attorney general of Arkansas.";
    let chunks = playback_chunks(text, true);
    assert!(chunks.len() >= 2, "should split into multiple chunks");
    // First chunk must end at a natural clause boundary.
    assert!(
        chunks[0].ends_with([')', '.', ';', ',', ':']),
        "first chunk should end at a natural boundary, got: {:?}",
        chunks[0]
    );
    // First chunk should be well under 100 chars for fast synthesis.
    assert!(
        chunks[0].len() <= 100,
        "first chunk should be ≤100 chars for fast synthesis, got {} chars",
        chunks[0].len()
    );
}

#[test]
fn chunking_preserves_every_word_and_punctuation_mark_in_order() {
    let text = "Hello, world! This is the reader; it reads text aloud. Does it pause? \
                Yes: at commas, periods, and colons. "
        .repeat(12);
    for shorten_first_chunk in [true, false] {
        let chunks = playback_chunks(&text, shorten_first_chunk);
        assert!(chunks.len() > 1);
        assert_eq!(words(&chunks.join(" ")), words(&text));
    }
}

#[test]
fn chunks_never_exceed_the_hard_limit() {
    let long_sentence = "word ".repeat(400);
    let text = format!("{long_sentence}. Short tail sentence.");
    for shorten_first_chunk in [true, false] {
        for chunk in playback_chunks(&text, shorten_first_chunk) {
            assert!(!chunk.trim().is_empty());
            assert!(
                chunk.len() <= ChunkLimits::BUFFERED.hard_limit,
                "chunk too long: {} chars",
                chunk.len()
            );
        }
    }
}

#[test]
fn fast_first_response_keeps_first_chunk_short() {
    let text =
        "The quick brown fox jumps over the lazy dog, then runs into the forest. ".repeat(10);
    let fast = playback_chunks(&text, true);
    let normal = playback_chunks(&text, false);
    assert!(fast[0].len() <= FIRST_CHUNK_MAX_CHARS + 20);
    assert!(normal[0].len() > fast[0].len());
}

#[test]
fn streaming_reads_each_long_sentence_whole_in_its_own_chunk() {
    let sentence = |n: usize, len: usize| {
        let mut s = format!("Frase {n} ");
        while s.len() < len - 1 {
            s.push_str("palavra ");
        }
        format!("{}.", s.trim_end())
    };
    // Two sentences of about 170 chars are two chunks, one per
    // sentence, with either limits.
    let first = sentence(1, 170);
    let second = sentence(2, 170);
    let pair = format!("{first} {second}");
    for limits in [ChunkLimits::BUFFERED, ChunkLimits::STREAMING] {
        assert_eq!(
            plan_chunks(&pair, false, limits, &spoken_as_written(Lang::EnUs)),
            vec![first.clone(), second.clone()]
        );
    }
    // A 400-char sentence: cut by the buffered limits, whole when streaming.
    let long = sentence(3, 400);
    assert!(
        plan_chunks(
            &long,
            false,
            ChunkLimits::BUFFERED,
            &spoken_as_written(Lang::EnUs)
        )
        .len()
            > 1
    );
    assert_eq!(
        plan_chunks(
            &long,
            false,
            ChunkLimits::STREAMING,
            &spoken_as_written(Lang::EnUs)
        ),
        vec![long.clone()]
    );
}

#[test]
fn streaming_chunks_never_exceed_their_hard_limit() {
    let long_sentence = "palavra ".repeat(300);
    let text = format!("{long_sentence}. Uma frase curta no fim.");
    for shorten_first_chunk in [true, false] {
        let chunks = plan_chunks(
            &text,
            shorten_first_chunk,
            ChunkLimits::STREAMING,
            &spoken_as_written(Lang::EnUs),
        );
        assert_eq!(words(&chunks.join(" ")), words(&text));
        for chunk in chunks {
            assert!(
                chunk.len() <= ChunkLimits::STREAMING.hard_limit,
                "{}",
                chunk.len()
            );
        }
    }
}

/// Models the single-engine pipeline: chunks are synthesized one after
/// another while earlier ones play, audio length is proportional to chunk
/// length, and synthesis takes `rtf` times the audio length. Returns total
/// seconds the player waits for a chunk after playback has started.
fn simulated_playback_stall_secs(chunks: &[String], rtf: f32) -> f32 {
    const AUDIO_SECS_PER_CHAR: f32 = 0.072;
    let mut synth_done = 0.0_f32;
    let ready_at: Vec<f32> = chunks
        .iter()
        .map(|chunk| {
            synth_done += rtf * chunk.len() as f32 * AUDIO_SECS_PER_CHAR;
            synth_done
        })
        .collect();
    let mut playhead = ready_at[0];
    let mut stall = 0.0;
    for (chunk, ready) in chunks.iter().zip(ready_at) {
        if ready > playhead {
            stall += ready - playhead;
            playhead = ready;
        }
        playhead += chunk.len() as f32 * AUDIO_SECS_PER_CHAR;
    }
    stall
}

/// Kokoro once read this at 0.8 to 0.9 of real time, and a third chunk of 180
/// characters left a silence of 3 s.
const MULTI_PARAGRAPH_TEXT: &str = "The first paragraph is short, but it has commas, semicolons; and a question? It also ends with a period.

The second paragraph keeps going, with more clauses, more commas, and more pauses, so that the text is split into many segments before phonemization.

Finally, the third paragraph closes the test. If you can hear this sentence, playback reached the end!";

#[test]
fn multi_paragraph_playback_does_not_stall_at_near_realtime_synthesis() {
    let chunks = playback_chunks(MULTI_PARAGRAPH_TEXT, true);
    assert_eq!(words(&chunks.join(" ")), words(MULTI_PARAGRAPH_TEXT));
    for rtf in [0.3, 0.4, 0.5] {
        let stall = simulated_playback_stall_secs(&chunks, rtf);
        assert!(
            stall < 0.25,
            "rtf={rtf}: player stalled {stall:.2}s with chunks {chunks:?}"
        );
    }
}

#[test]
fn long_text_playback_does_not_stall_at_near_realtime_synthesis() {
    let text = MULTI_PARAGRAPH_TEXT.repeat(6);
    let chunks = playback_chunks(&text, true);
    for rtf in [0.3, 0.4, 0.5] {
        let stall = simulated_playback_stall_secs(&chunks, rtf);
        assert!(stall < 0.25, "rtf={rtf}: player stalled {stall:.2}s");
    }
}
