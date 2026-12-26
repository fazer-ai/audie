//! CJK marks, brackets and full-width numbers (fazer-ai/audie#36).

use super::*;

fn chunks_of(text: &str, lang: Lang) -> Vec<String> {
    plan_chunks(text, true, ChunkLimits::BUFFERED, &spoken_as_written(lang))
}

/// A run of marks ends one sentence, with the closing quotes after it.
#[test]
fn a_run_of_marks_ends_one_sentence() {
    for (text, sentences) in [
        ("本当に！？", vec!["本当に！？"]),
        ("本当に！？はい。", vec!["本当に！？", "はい。"]),
        ("すごい！！！次へ。", vec!["すごい！！！", "次へ。"]),
        ("そうか……。わかった。", vec!["そうか……。", "わかった。"]),
        (
            "他说：“真的吗？！”我点头。",
            vec!["他说：“真的吗？！”", "我点头。"],
        ),
        ("真的吗？！」他点头。", vec!["真的吗？！」", "他点头。"]),
        ("本当に！？ はい。", vec!["本当に！？", "はい。"]),
        ("そうか。）次へ。", vec!["そうか。）", "次へ。"]),
        ("やった！』」次へ。", vec!["やった！』」", "次へ。"]),
        ("そうか。…次へ。", vec!["そうか。…", "次へ。"]),
        ("そうか。】", vec!["そうか。】"]),
    ] {
        assert_eq!(chunks_of(text, Lang::Ja), sentences, "{text}");
    }
}

/// A dictionary term with a full-width bracket or mark inside is never cut,
/// wherever it falls against the budget.
#[test]
fn a_term_with_a_full_width_bracket_is_never_cut() {
    for term in [
        "（补充说明）正文",
        "什么？）正文",
        "你好！世界",
        "第一：第二",
    ] {
        let rules = with_dictionary(Lang::Zh, &[term]);
        for pad in 0..120 {
            let text = format!("{} {term} {}。", "经".repeat(pad), "济".repeat(120));
            for shorten in [true, false] {
                let chunks = plan_chunks(&text, shorten, ChunkLimits::BUFFERED, &rules);
                assert!(
                    chunks.iter().any(|c| c.contains(term)),
                    "{term} cut at pad {pad}: {chunks:?}"
                );
            }
        }
    }
}

/// A clause cut takes the closing bracket after its mark.
#[test]
fn a_clause_cut_keeps_the_closing_bracket() {
    let text = format!("{}「はい、」{}。", "経".repeat(40), "済".repeat(60));
    assert_eq!(
        chunks_of(&text, Lang::Ja)[0],
        format!("{}「はい、」", "経".repeat(40))
    );
}

/// Without a clause, no chunk starts with a mark that ends what is before it.
#[test]
fn the_hard_cut_never_leaves_a_mark_at_the_start() {
    for pad in 95..115 {
        let text = format!("{}……）{}", "経".repeat(pad), "済".repeat(60));
        let chunks = chunks_of(&text, Lang::Ja);
        assert!(chunks.iter().any(|c| c.contains("……）")), "{chunks:?}");
        assert!(
            chunks
                .iter()
                .all(|c| c.len() <= ChunkLimits::BUFFERED.hard_limit)
        );
    }
    // Nothing but marks: the limit still holds.
    let chunks = chunks_of(&"…".repeat(400), Lang::Ja);
    assert!(
        chunks
            .iter()
            .all(|c| c.len() <= ChunkLimits::BUFFERED.hard_limit)
    );
    assert_eq!(chunks.concat(), "…".repeat(400));
}

/// The full-width comma of a number is no clause boundary, in full-width or
/// ASCII digits, and neither is the colon of a time.
#[test]
fn full_width_numbers_are_not_cut() {
    for number in ["１２，３４５", "12，345", "１０：３０", "３．５"] {
        for pad in 0..115 {
            let text = format!("{}{number}{}。", "经".repeat(pad), "济".repeat(120));
            for shorten in [true, false] {
                let rules = spoken_as_written(Lang::Zh);
                let chunks = plan_chunks(&text, shorten, ChunkLimits::BUFFERED, &rules);
                assert!(
                    chunks.iter().any(|c| c.contains(number)),
                    "{number} cut at pad {pad}: {chunks:?}"
                );
            }
        }
    }
    // Between words the same comma still ends a clause.
    let text = format!("{}，{}。", "经".repeat(50), "济".repeat(30));
    assert_eq!(
        chunks_of(&text, Lang::Zh)[0],
        format!("{}，", "经".repeat(50))
    );
}
