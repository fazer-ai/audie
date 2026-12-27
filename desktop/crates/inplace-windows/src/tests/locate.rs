use std::time::Duration;

use audie_inplace::SurfaceError;

use super::fake::{APP, Fake, WINDOW};
use crate::host::Passage;
use crate::locate::locate;

const TEXT: &str = "um texto selecionado";

#[test]
fn the_selection_of_the_focused_element_is_found() {
    let fake = Fake::new(TEXT);
    let found = locate(&fake, Some(APP), TEXT).unwrap();
    assert_eq!(found.selection.text().unwrap(), TEXT);
    assert_eq!(found.window, WINDOW);
    assert!(locate(&fake, None, TEXT).is_some());
}

#[test]
fn the_text_may_be_in_an_element_around_the_focused_one() {
    let fake = Fake::new(TEXT);
    fake.world().depth = 13;
    assert!(locate(&fake, Some(APP), TEXT).is_some());
    fake.world().depth = 14;
    assert!(locate(&fake, Some(APP), TEXT).is_none());
}

#[test]
fn another_selection_or_another_app_is_not_taken() {
    let fake = Fake::new("outro texto");
    assert!(locate(&fake, Some(APP), TEXT).is_none());
    let fake = Fake::new(TEXT);
    assert!(locate(&fake, Some(APP + 1), TEXT).is_none());
    fake.world().front = None;
    assert!(locate(&fake, Some(APP), TEXT).is_none());
}

#[test]
fn a_page_of_webview2_is_of_the_app_of_its_window() {
    let fake = Fake::new(TEXT);
    fake.world().process = 900;
    assert!(locate(&fake, Some(APP), TEXT).is_some());
}

#[test]
fn our_own_windows_are_never_asked() {
    let fake = Fake::new(TEXT);
    let us = std::process::id();
    fake.world().process = us;
    fake.world().front = Some((WINDOW, us));
    assert!(locate(&fake, Some(us), TEXT).is_none());
}

#[test]
fn a_cold_page_is_asked_until_it_has_its_text() {
    let fake = Fake::new(TEXT);
    fake.world().framework = "Chrome";
    fake.world().text_at = Duration::from_millis(200);
    assert!(locate(&fake, Some(APP), TEXT).is_some());
    fake.world().text_at = Duration::from_secs(60);
    let before = fake.world().elapsed;
    assert!(locate(&fake, Some(APP), TEXT).is_none());
    let waited = fake.world().elapsed - before;
    assert!(waited >= Duration::from_secs(1), "{waited:?}");
    assert!(waited < Duration::from_millis(1100), "{waited:?}");
}

#[test]
fn any_other_app_is_asked_once() {
    let fake = Fake::new(TEXT);
    fake.world().text_at = Duration::from_millis(200);
    assert!(locate(&fake, Some(APP), TEXT).is_none());
    assert_eq!(fake.world().elapsed, Duration::ZERO);
}

#[test]
fn a_question_with_no_answer_is_asked_again() {
    let fake = Fake::new(TEXT);
    fake.world().silent_until = Duration::from_millis(200);
    assert!(locate(&fake, Some(APP), TEXT).is_some());
}

#[test]
fn an_app_that_does_not_answer_is_not_waited_for_long() {
    let fake = Fake::new(TEXT);
    fake.world().fail = Some(SurfaceError::Failed);
    fake.world().cost = Duration::from_millis(300);
    assert!(locate(&fake, Some(APP), TEXT).is_none());
    assert!(fake.world().elapsed < Duration::from_millis(1500));
}

#[test]
fn firefox_is_searched_for_a_selection_it_does_not_know_of() {
    let page = "Olá 👋🏽 antes.\num texto selecionado\ndepois";
    let fake = Fake::new(page);
    fake.world().framework = "Gecko";
    fake.world().unaware = true;
    fake.world().depth = 2;
    // The copy has other spaces than the page.
    let found = locate(&fake, Some(APP), "um texto\n\nselecionado").unwrap();
    assert_eq!(found.selection.text().unwrap(), TEXT);
    // Any other app that says that nothing is selected is right.
    fake.world().framework = "WPF";
    assert!(locate(&fake, Some(APP), TEXT).is_none());
}

#[test]
fn a_text_that_is_twice_in_the_page_is_not_guessed() {
    let fake = Fake::new("um texto selecionado e um texto selecionado");
    fake.world().framework = "Gecko";
    fake.world().unaware = true;
    assert!(locate(&fake, Some(APP), TEXT).is_none());
}

#[test]
fn firefox_with_another_selection_is_not_searched() {
    let fake = Fake::new("um texto selecionado e outro");
    fake.world().framework = "Gecko";
    fake.world().selected = 23..28;
    assert!(locate(&fake, Some(APP), TEXT).is_none());
}
