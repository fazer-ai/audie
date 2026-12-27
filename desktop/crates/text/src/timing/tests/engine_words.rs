//! When the words the engine reports start and end.

use super::*;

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
