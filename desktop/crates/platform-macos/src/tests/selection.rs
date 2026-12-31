use std::time::Duration;

use audie_platform::{PlatformError, Selection};
use audie_user_text::UserText;

use super::fake::{FakeMac, Node, app, plain};
use crate::clipboard::Clipboard;
use crate::host::Silence;
use crate::selection::read;

fn read_once(mac: &FakeMac) -> Result<Selection, PlatformError> {
    read(mac, &Clipboard::default())
}

fn text(result: Result<Selection, PlatformError>) -> (String, Option<u32>) {
    let selection = result.unwrap();
    (selection.text.into_exposed(), selection.process)
}

#[test]
fn accessibility_answers_without_touching_the_clipboard() {
    let mac = FakeMac::new();
    mac.focus(vec![Node {
        selected: Ok(" oi "),
        ..Node::default()
    }]);
    assert_eq!(text(read_once(&mac)), (" oi ".to_owned(), Some(1000)));
    assert_eq!(mac.count.get(), 100);
    assert!(mac.posted.borrow().is_empty());
    assert_eq!(mac.elapsed(), Duration::ZERO);
}

#[test]
fn a_page_answers_by_markers_from_an_element_above() {
    let mac = FakeMac::new();
    mac.focus(vec![
        Node {
            role: "AXGroup",
            selected: Ok(""),
            ..Node::default()
        },
        Node::default(),
        Node {
            role: "AXWebArea",
            marked: Ok("da página"),
            ..Node::default()
        },
    ]);
    assert_eq!(text(read_once(&mac)), ("da página".to_owned(), Some(1002)));
}

#[test]
fn an_app_that_settles_late_is_asked_again() {
    let mac = FakeMac::new();
    mac.after(100, |mac| {
        mac.focus(vec![Node {
            selected: Ok("tarde"),
            ..Node::default()
        }]);
    });
    assert_eq!(text(read_once(&mac)).0, "tarde");
    assert!(mac.posted.borrow().is_empty());
}

#[test]
fn a_password_is_never_read_nor_copied() {
    let mac = FakeMac::new();
    mac.focus(vec![Node {
        subrole: "AXSecureTextField",
        selected: Ok("segredo"),
        ..Node::default()
    }]);
    assert_eq!(read_once(&mac), Err(PlatformError::Protected));
    assert!(mac.posted.borrow().is_empty());
}

#[test]
fn an_app_that_does_not_say_is_copied_from_and_the_clipboard_goes_back() {
    let mac = FakeMac::new();
    *mac.tree.borrow_mut() = Err(Silence::Unknown);
    mac.copies("copiado", 80);
    let clipboard = Clipboard::default();
    assert_eq!(
        text(read(&mac, &clipboard)),
        ("copiado".to_owned(), Some(10))
    );
    clipboard.settle(&mac);
    assert!(mac.has(&plain("antes")));
}

#[test]
fn an_app_that_hangs_is_asked_once_and_reported_as_such() {
    let mac = FakeMac::new();
    *mac.tree.borrow_mut() = Err(Silence::TimedOut);
    assert_eq!(read_once(&mac), Err(PlatformError::TimedOut));
    assert_eq!(mac.focus_asked.get(), 1);
}

#[test]
fn nothing_selected_leaves_the_clipboard_alone() {
    let mac = FakeMac::new();
    assert_eq!(read_once(&mac), Err(PlatformError::NothingSelected));
    assert_eq!(mac.count.get(), 100);
}

#[test]
fn without_permission_nothing_is_tried() {
    let mac = FakeMac::new();
    mac.trusted.set(false);
    assert_eq!(read_once(&mac), Err(PlatformError::NotAllowed));
    assert_eq!(mac.focus_asked.get(), 0);
    assert!(mac.posted.borrow().is_empty());
}

#[test]
fn with_chosen_apps_only_those_get_keys() {
    let mac = FakeMac::new();
    mac.trusted_for_all.set(Some(false));
    assert_eq!(read_once(&mac), Err(PlatformError::NotAllowed));
    assert!(mac.posted.borrow().is_empty());

    mac.allowed.borrow_mut().push("com.apple.TextEdit");
    mac.copies("copiado", 20);
    assert_eq!(text(read_once(&mac)).0, "copiado");
}

#[test]
fn an_app_switched_to_while_asking_is_not_copied_from() {
    let mac = FakeMac::new();
    mac.after(50, |mac| mac.switch_to(app("com.other", 11)));
    assert!(matches!(read_once(&mac), Err(PlatformError::Failed { .. })));
    assert!(mac.posted.borrow().is_empty());
}

#[test]
fn the_text_is_not_in_what_gets_logged() {
    let mac = FakeMac::new();
    mac.copies("segredo", 0);
    let shown = format!("{:?} {:?}", read_once(&mac), mac.clipboard.borrow());
    assert!(
        !shown.contains("segredo") && !shown.contains("antes"),
        "{shown}"
    );
    assert!(shown.contains(&format!("{:?}", UserText::new("segredo"))));
}
