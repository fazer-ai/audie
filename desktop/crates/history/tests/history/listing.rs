use audie_history::{History, Kind, ListQuery, MAX_PAGE, PREVIEW_CHARS};
use audie_user_text::UserText;

use crate::support::{Fixture, dictation, reading, texts, texts_of};

fn search(history: &History, typed: &str) -> Vec<String> {
    let query = ListQuery {
        search: UserText::new(typed),
        ..ListQuery::default()
    };
    texts_of(history, &query)
}

#[test]
fn the_newest_comes_first_whatever_the_order_they_were_added() {
    let fixture = Fixture::new();
    for (seconds, text) in [(2, "meio"), (3, "novo"), (1, "velho"), (3, "mais novo")] {
        fixture.history.add_reading(reading(seconds, text)).unwrap();
    }
    assert_eq!(
        texts(&fixture.history),
        ["mais novo", "novo", "meio", "velho"]
    );
}

#[test]
fn pages_cover_everything_once_even_when_entries_come_and_go() {
    let fixture = Fixture::new();
    // Two at each moment, so a page ends between entries of the same time.
    let ids: Vec<_> = (0..10)
        .map(|n| {
            let new = reading(n / 2, &n.to_string());
            fixture.history.add_reading(new).unwrap()
        })
        .collect();

    let mut query = ListQuery::default();
    let mut seen = Vec::new();
    loop {
        let page = fixture.history.list(&query, 3).unwrap();
        assert!(page.entries.len() <= 3);
        let last = page.entries.last().unwrap().id;
        seen.extend(page.entries.into_iter().map(|e| e.preview.into_exposed()));
        query.after = page.next;
        if query.after.is_none() {
            break;
        }
        // The entry a page ends with goes away at times.
        if seen.len() == 3 {
            fixture.history.delete(last).unwrap();
        }
        fixture.history.add_reading(reading(100, "novo")).unwrap();
    }
    let expected: Vec<_> = (0..ids.len()).rev().map(|n| n.to_string()).collect();
    assert_eq!(seen, expected);
}

#[test]
fn a_page_that_ends_with_the_last_entry_has_no_next() {
    let fixture = Fixture::new();
    for n in 0..3 {
        fixture.history.add_reading(reading(n, "x")).unwrap();
    }
    let all = ListQuery::default();
    assert_eq!(fixture.history.list(&all, 3).unwrap().next, None);
    assert!(fixture.history.list(&all, 2).unwrap().next.is_some());
}

#[test]
fn the_size_of_a_page_has_limits() {
    let fixture = Fixture::new();
    for n in 0..=i64::from(MAX_PAGE) {
        fixture.history.add_reading(reading(n, "x")).unwrap();
    }
    let sizes = [0, u32::MAX].map(|size| {
        let page = fixture.history.list(&ListQuery::default(), size).unwrap();
        page.entries.len()
    });
    assert_eq!(sizes, [1, MAX_PAGE as usize]);
}

#[test]
fn the_list_can_have_one_kind_or_only_the_favorites() {
    let fixture = Fixture::new();
    let favorite = fixture.history.add_reading(reading(1, "lido")).unwrap();
    fixture.history.add_reading(reading(2, "lido 2")).unwrap();
    fixture
        .history
        .add_dictation(dictation(3, "ditado"))
        .unwrap();
    fixture.history.set_favorite(favorite, true).unwrap();

    let listed = |kind, favorites_only| {
        let query = ListQuery {
            kind,
            favorites_only,
            ..ListQuery::default()
        };
        texts_of(&fixture.history, &query)
    };
    assert_eq!(listed(Some(Kind::Reading), false), ["lido 2", "lido"]);
    assert_eq!(listed(Some(Kind::Dictation), false), ["ditado"]);
    assert_eq!(listed(None, true), ["lido"]);
    assert!(listed(Some(Kind::Dictation), true).is_empty());
}

#[test]
fn search_finds_every_word_by_its_beginning_without_accents_or_case() {
    let fixture = Fixture::new();
    for (n, text) in ["A reunião é amanhã", "Reunião de ontem", "Visite fazer.ai"]
        .into_iter()
        .enumerate()
    {
        let new = reading(i64::try_from(n).unwrap(), text);
        fixture.history.add_reading(new).unwrap();
    }
    let history = &fixture.history;
    assert_eq!(search(history, "REUNI amanha"), ["A reunião é amanhã"]);
    // The accent as a character of its own, as macOS writes file names.
    assert_eq!(search(history, "reunia\u{303}o").len(), 2);
    assert_eq!(search(history, "fazer.ai"), ["Visite fazer.ai"]);
    assert!(search(history, "reunião visite").is_empty());
    assert_eq!(search(history, "  ").len(), 3);
}

#[test]
fn what_is_typed_is_never_an_operator() {
    let fixture = Fixture::new();
    fixture
        .history
        .add_reading(reading(0, "cães e gatos"))
        .unwrap();
    let history = &fixture.history;
    for typed in [
        "\"",
        "cães\"",
        "* cães",
        "cães -",
        "(cães",
        "NEAR(",
        "^cães",
        "text:cães",
        "!?",
        "a\0b",
        "cães AND gatos",
        "cães OR nada",
    ] {
        // It answers without an error, whatever it finds.
        search(history, typed);
    }
    assert_eq!(search(history, "cães\" *").len(), 1);
    assert!(search(history, "cães OR nada").is_empty());
    assert!(search(history, "!?").is_empty());
}

#[test]
fn a_deleted_entry_is_not_found() {
    let fixture = Fixture::new();
    let id = fixture.history.add_reading(reading(0, "gatos")).unwrap();
    fixture.history.add_reading(reading(1, "cães")).unwrap();
    fixture.history.delete(id).unwrap();
    assert!(search(&fixture.history, "gatos").is_empty());
    assert_eq!(search(&fixture.history, "cães"), ["cães"]);
}

#[test]
fn a_long_text_is_listed_by_its_beginning() {
    let fixture = Fixture::new();
    let exact = "ã".repeat(PREVIEW_CHARS);
    let long = format!("{exact}ã");
    fixture.history.add_reading(reading(1, &exact)).unwrap();
    fixture.history.add_reading(reading(2, &long)).unwrap();
    let page = fixture.history.list(&ListQuery::default(), 10).unwrap();
    let shown: Vec<_> = page
        .entries
        .iter()
        .map(|entry| (entry.preview.expose(), entry.truncated))
        .collect();
    assert_eq!(shown, [(exact.as_str(), true), (exact.as_str(), false)]);
}

#[test]
fn the_list_says_which_dictations_are_not_what_was_heard() {
    let fixture = Fixture::new();
    for (seconds, raw) in [(3, "bom dia"), (2, " Bom dia. "), (1, "Bom dia.")] {
        let new = audie_history::NewDictation {
            raw: UserText::new(raw),
            ..dictation(seconds, "Bom dia.")
        };
        fixture.history.add_dictation(new).unwrap();
    }
    fixture.history.add_reading(reading(0, "Bom dia.")).unwrap();
    let page = fixture.history.list(&ListQuery::default(), 9).unwrap();
    let edited: Vec<_> = page.entries.iter().map(|entry| entry.was_edited).collect();
    assert_eq!(edited, [true, false, false, false]);
}
