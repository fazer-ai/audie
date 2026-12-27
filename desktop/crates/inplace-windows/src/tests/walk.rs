use std::ops::Range;
use std::time::Duration;

use audie_inplace::SurfaceError;

use super::fake::{Fake, FakePassage, Unit};
use crate::align::align;
use crate::host::{Desktop, Passage};
use crate::walk::Walk;

const TEXT: &str = "Olá, 👍🏽 São Paulo!\nA família 👨\u{200d}👩\u{200d}👧 lê\n  às 14h30.";

fn walk(fake: &Fake, read: &str) -> Walk<FakePassage> {
    let selection = fake.selection();
    let text = align(read, selection.text().unwrap()).unwrap();
    Walk::new(text, selection)
}

fn on_time() -> bool {
    false
}

/// The words of a text with their places in UTF-16.
fn words(text: &str) -> Vec<(Range<u32>, &str)> {
    let mut at = 0;
    text.split_inclusive(char::is_whitespace)
        .filter_map(|piece| {
            let word = piece.trim_end();
            let from = at;
            at += piece.encode_utf16().count() as u32;
            let to = from + word.encode_utf16().count() as u32;
            (!word.is_empty()).then_some((from..to, word))
        })
        .collect()
}

fn text_at(walk: &mut Walk<FakePassage>, range: Range<u32>) -> Result<String, SurfaceError> {
    walk.place(range, &on_time)
        .map(|passage| passage.unwrap().text().unwrap())
}

#[test]
fn every_word_is_placed_whatever_the_app_counts() {
    for unit in [Unit::Grapheme, Unit::Utf16] {
        let fake = Fake::new(TEXT);
        fake.world().unit = unit;
        let mut walk = walk(&fake, TEXT);
        for (range, word) in words(TEXT) {
            assert_eq!(text_at(&mut walk, range).unwrap(), word, "{unit:?}");
        }
    }
}

#[test]
fn the_words_of_a_copy_are_placed_in_the_text_of_the_app() {
    // The app has a bullet and spaces the copy does not have, and starts before the selection.
    let app = "antes • um        \n• dois   \n três";
    let fake = Fake::new(app);
    fake.world().selected = 8..app.encode_utf16().count();
    let read = "um\r\n\r\ndois\r\n\r\ntrês";
    let mut walk = walk(&fake, read);
    for (range, word) in words(read) {
        assert_eq!(text_at(&mut walk, range).unwrap(), word);
    }
}

#[test]
fn a_word_before_the_last_one_is_found_too() {
    let fake = Fake::new(TEXT);
    let mut walk = walk(&fake, TEXT);
    let words = words(TEXT);
    for at in [5, 0, 7, 3] {
        let (range, word) = words[at].clone();
        assert_eq!(text_at(&mut walk, range).unwrap(), word);
    }
}

#[test]
fn a_word_asked_again_costs_nothing_and_the_next_one_little() {
    let text = "palavra ".repeat(200);
    let fake = Fake::new(&text);
    let mut walk = walk(&fake, &text);
    let words = words(&text);
    let mut cost = |at: usize| {
        fake.world().questions = 0;
        walk.place(words[at].0.clone(), &on_time).unwrap();
        fake.world().questions
    };
    cost(150);
    assert_eq!(cost(150), 0);
    assert!(cost(151) <= 8);
}

#[test]
fn a_range_of_spaces_is_nowhere() {
    let fake = Fake::new("um  dois");
    let mut walk = walk(&fake, "um  dois");
    assert!(walk.place(2..4, &on_time).unwrap().is_none());
}

#[test]
fn a_word_that_changed_is_not_placed_until_asked_to_try_again() {
    let fake = Fake::new("um dois três");
    let mut walk = walk(&fake, "um dois três");
    fake.world().text = "um 2222 três".into();
    assert_eq!(text_at(&mut walk, 3..7), Err(SurfaceError::Failed));
    fake.world().text = "um dois três".into();
    fake.world().questions = 0;
    assert_eq!(text_at(&mut walk, 3..7), Err(SurfaceError::Failed));
    assert_eq!(fake.world().questions, 0);
    walk.forget_missing();
    assert_eq!(text_at(&mut walk, 3..7).unwrap(), "dois");
}

#[test]
fn a_walk_that_is_late_stops_and_can_go_on_later() {
    let fake = Fake::new("um dois três");
    let mut walk = walk(&fake, "um dois três");
    fake.world().cost = Duration::from_millis(100);
    fake.world().questions = 0;
    let until = fake.now() + Duration::from_millis(250);
    let late = || fake.now() >= until;
    assert_eq!(walk.place(3..7, &late).err(), Some(SurfaceError::Failed));
    assert!(fake.world().questions <= 5);
    assert_eq!(text_at(&mut walk, 3..7).unwrap(), "dois");
}

#[test]
fn an_app_that_is_gone_says_so() {
    let fake = Fake::new("um dois");
    let mut walk = walk(&fake, "um dois");
    fake.world().fail = Some(SurfaceError::Gone);
    assert_eq!(walk.place(0..2, &on_time).err(), Some(SurfaceError::Gone));
}
