use std::time::Duration;

use audie_platform::PlatformError;
use audie_user_text::UserText;

use super::fake::{FakeWindows, HIGH, Node, plain, window};
use crate::clipboard::Clipboard;
use crate::host::{Board, Integrity, Silence};
use crate::insertion::insert;

fn dictate(windows: &FakeWindows, clipboard: &Clipboard) -> Result<(), PlatformError> {
    insert(windows, clipboard, &UserText::new("ditado"), None)
}

fn on_clipboard(windows: &FakeWindows) -> String {
    windows.text().unwrap().value.unwrap().into_exposed()
}

#[test]
fn a_slow_app_still_finds_the_dictation_and_then_the_clipboard_goes_back() {
    let (windows, clipboard) = (FakeWindows::new(), Clipboard::default());
    windows.on_shortcut(|windows| {
        windows.after(900, |windows| assert_eq!(on_clipboard(windows), "ditado"));
    });
    dictate(&windows, &clipboard).unwrap();
    assert!(windows.elapsed() < Duration::from_millis(100), "it waited");

    clipboard.settle(&windows);
    assert!(windows.has(&plain("antes")));
    assert!(windows.elapsed() >= Duration::from_secs(1));
}

#[test]
fn what_the_user_copies_after_the_paste_stays() {
    let (windows, clipboard) = (FakeWindows::new(), Clipboard::default());
    dictate(&windows, &clipboard).unwrap();
    windows.after(300, |windows| windows.app_writes(&plain("do usuário")));
    clipboard.settle(&windows);
    assert!(windows.has(&plain("do usuário")));
}

#[test]
fn what_the_user_copies_right_before_the_paste_goes_back() {
    let (windows, clipboard) = (FakeWindows::new(), Clipboard::default());
    *windows.after_saving.borrow_mut() =
        Some(Box::new(|windows| windows.app_writes(&plain("do usuário"))));
    dictate(&windows, &clipboard).unwrap();
    assert_eq!(on_clipboard(&windows), "ditado");
    clipboard.settle(&windows);
    assert!(windows.has(&plain("do usuário")));
}

#[test]
fn settling_twice_restores_once() {
    let (windows, clipboard) = (FakeWindows::new(), Clipboard::default());
    dictate(&windows, &clipboard).unwrap();
    clipboard.settle(&windows);
    let sequence = windows.sequence.get();
    clipboard.settle(&windows);
    assert_eq!(windows.sequence.get(), sequence);
}

#[test]
fn a_second_dictation_does_not_take_the_first_for_the_users_copy() {
    let (windows, clipboard) = (FakeWindows::new(), Clipboard::default());
    dictate(&windows, &clipboard).unwrap();
    // The app is slow to paste the first one.
    windows.after(900, |windows| assert_eq!(on_clipboard(windows), "ditado"));
    insert(&windows, &clipboard, &UserText::new("segundo"), None).unwrap();
    assert_eq!(on_clipboard(&windows), "segundo");
    clipboard.settle(&windows);
    assert!(windows.has(&plain("antes")));
}

#[test]
fn a_password_field_gets_nothing() {
    let windows = FakeWindows::new();
    windows.focus(vec![Node {
        password: Ok(true),
        ..Node::default()
    }]);
    assert_eq!(
        dictate(&windows, &Clipboard::default()),
        Err(PlatformError::Protected)
    );
    assert!(windows.untouched());
}

#[test]
fn an_app_that_does_not_answer_is_pasted_into() {
    for silence in [Silence::Unknown, Silence::TimedOut] {
        let windows = FakeWindows::new();
        windows.is_silent(silence);
        assert_eq!(dictate(&windows, &Clipboard::default()), Ok(()));
    }
}

#[test]
fn an_app_opened_as_administrator_is_reported_not_pasted_into() {
    let windows = FakeWindows::new();
    let elevated = Integrity::Level(HIGH);
    windows.integrity.borrow_mut().insert(10, elevated);
    assert_eq!(
        dictate(&windows, &Clipboard::default()),
        Err(PlatformError::NotAllowed)
    );
    assert!(windows.untouched());
}

#[test]
fn a_window_switched_to_at_the_last_moment_gets_nothing() {
    let windows = FakeWindows::new();
    *windows.after_saving.borrow_mut() =
        Some(Box::new(|windows| windows.switch_to(window("Other", 11))));
    assert!(matches!(
        dictate(&windows, &Clipboard::default()),
        Err(PlatformError::Failed { .. })
    ));
    assert!(windows.posted.borrow().is_empty());
    assert!(windows.has(&plain("antes")));
}

#[test]
fn keys_that_fail_give_the_clipboard_back_at_once() {
    let windows = FakeWindows::new();
    windows.takes_keys.set(false);
    assert!(dictate(&windows, &Clipboard::default()).is_err());
    assert!(windows.has(&plain("antes")));
}

#[test]
fn a_write_that_fails_half_way_gives_the_clipboard_back() {
    let windows = FakeWindows::new();
    windows.fails_to_write.set(true);
    assert!(dictate(&windows, &Clipboard::default()).is_err());
    assert!(windows.posted.borrow().is_empty());
    assert!(windows.has(&plain("antes")));
}

#[test]
fn no_text_does_nothing() {
    let windows = FakeWindows::new();
    insert(&windows, &Clipboard::default(), &UserText::default(), None).unwrap();
    assert!(windows.untouched());
}
