use std::time::Duration;

use super::fake::{Fake, Object, node};
use crate::host::{Deadline, Desktop, Silence};
use crate::letters::Letters;
use crate::selection::placed;

fn place(fake: &Fake, path: &str, text: &str) -> Option<Letters> {
    let deadline = Deadline(fake.now() + Duration::from_secs(1));
    placed(fake, &node(path), text, &deadline).unwrap()
}

fn path_and_range(letters: &Letters, range: std::ops::Range<u32>) -> Vec<(String, i32, i32)> {
    let runs = letters.runs(range).into_iter();
    runs.map(|r| (r.node.path, r.range.start, r.range.end))
        .collect()
}

/// A page of two paragraphs, the first with a link and an image in it.
fn page() -> Fake {
    let fake = Fake::with_app("Firefox", "Gecko");
    fake.put(
        "app/page",
        &["app/one", "app/two"],
        Object::selected("\u{fffc}\u{fffc}"),
    );
    fake.put(
        "app/one",
        &["app/link", "app/image"],
        Object::selected("See \u{fffc} now\u{fffc}."),
    );
    fake.put("app/link", &[], Object::selected("this"));
    fake.put("app/image", &[], Object::default());
    fake.put("app/two", &[], Object::selected("The end."));
    fake
}

#[test]
fn a_page_is_read_through_its_paragraphs_and_links() {
    let letters = place(&page(), "app/page", "See this now.\n\nThe end.").unwrap();
    assert_eq!(
        path_and_range(&letters, 4..12),
        [("app/link".into(), 0, 4), ("app/one".into(), 6, 9)]
    );
    assert_eq!(path_and_range(&letters, 19..23), [("app/two".into(), 4, 8)]);
}

#[test]
fn a_selection_that_starts_and_ends_inside_paragraphs_takes_only_that() {
    let fake = page();
    fake.change("app/one", |o| o.selection = Some(6..12));
    fake.change("app/two", |o| o.selection = Some(0..3));
    let letters = place(&fake, "app/page", "now.\nThe").unwrap();
    assert_eq!(path_and_range(&letters, 5..8), [("app/two".into(), 0, 3)]);
    assert!(place(&fake, "app/page", "See this now.\n\nThe end.").is_none());
}

#[test]
fn the_middle_of_a_page_is_not_asked_what_is_selected_of_it() {
    let fake = page();
    fake.put(
        "app/page",
        &["app/one", "app/two", "app/one"],
        Object::selected("\u{fffc}\u{fffc}\u{fffc}"),
    );
    // Whole, whatever it says: it is between two others.
    fake.change("app/two", |o| o.selection = None);
    fake.calls.borrow_mut().clear();
    let text = "See this now. The end. See this now.";
    assert!(place(&fake, "app/page", text).is_some());
    let asked = |name: &str| fake.calls.borrow().iter().filter(|c| **c == name).count();
    // The page, and what is inside the first and the last paragraph.
    assert!(asked("selection") <= 7, "{}", asked("selection"));
}

#[test]
fn chromium_ends_a_selection_early_after_an_emoji() {
    let fake = Fake::with_app("Chrome", "Chromium");
    let short = Object {
        selection: Some(0..9),
        ..Object::text("oi 😀 o fim aqui")
    };
    fake.put("app/p", &[], short);
    let letters = place(&fake, "app/p", "oi 😀 o fim").unwrap();
    assert_eq!(path_and_range(&letters, 8..11), [("app/p".into(), 7, 10)]);
    // One character for one emoji: what is further was not selected.
    assert!(place(&fake, "app/p", "oi 😀 o fim aqui").is_none());
}

#[test]
fn a_document_of_libre_office_is_a_row_of_paragraphs() {
    let fake = Fake::with_app("soffice", "VCL");
    fake.put(
        "app/document",
        &["app/a", "app/b", "app/c", "app/d"],
        Object::default(),
    );
    fake.put("app/a", &[], Object::selected("Zero."));
    fake.put("app/b", &[], Object::selected("One."));
    fake.put("app/c", &[], Object::selected("Two."));
    fake.put("app/d", &[], Object::text("Nor this."));
    let letters = place(&fake, "app/c", "Zero.\nOne.\nTwo.").unwrap();
    assert_eq!(path_and_range(&letters, 6..10), [("app/b".into(), 0, 4)]);
    assert_eq!(path_and_range(&letters, 11..15), [("app/c".into(), 0, 4)]);
}

#[test]
fn a_page_too_long_to_read_in_time_is_given_up_on() {
    let fake = page();
    fake.call_takes.set(Duration::from_millis(100));
    let deadline = Deadline(fake.now() + Duration::from_millis(400));
    assert_eq!(
        placed(&fake, &node("app/page"), "anything", &deadline),
        Err(Silence::TimedOut)
    );
}
