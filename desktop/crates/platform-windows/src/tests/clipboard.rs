use std::time::Duration;

use audie_platform::PlatformError;
use audie_user_text::UserText;

use super::fake::{FakeWindows, plain, window};
use crate::clipboard::Clipboard;
use crate::host::Contents;

fn copy(windows: &FakeWindows) -> Result<Option<String>, PlatformError> {
    let target = windows.front.borrow().clone().unwrap();
    Clipboard::default()
        .copy_from(windows, &target)
        .map(|text| text.map(UserText::into_exposed))
}

fn copied(text: &str) -> Result<Option<String>, PlatformError> {
    Ok(Some(text.to_owned()))
}

fn image() -> Contents {
    Contents(vec![(8, vec![1, 2]), (0xC123, vec![3])])
}

#[test]
fn an_image_on_the_clipboard_survives_a_copy() {
    let windows = FakeWindows::new();
    windows.clipboard.replace(image());
    windows.copies("texto", 30);
    assert_eq!(copy(&windows), copied("texto"));
    assert!(windows.has(&image()));
}

#[test]
fn an_empty_clipboard_is_empty_again() {
    let windows = FakeWindows::new();
    windows.clipboard.replace(Contents::default());
    windows.copies("texto", 30);
    assert_eq!(copy(&windows), copied("texto"));
    assert!(windows.has(&Contents::default()));
}

#[test]
fn an_app_that_empties_the_clipboard_first_is_waited_for() {
    let windows = FakeWindows::new();
    windows.on_shortcut(|windows| {
        windows.app_writes(&Contents::default());
        windows.after(120, |windows| windows.app_writes(&plain("texto")));
    });
    assert_eq!(copy(&windows), copied("texto"));
    assert!(windows.has(&plain("antes")));
}

#[test]
fn an_app_that_writes_again_as_it_is_read_is_still_the_one_that_copied() {
    let windows = FakeWindows::new();
    windows.on_shortcut(|windows| windows.app_writes(&Contents::default()));
    *windows.before_reading.borrow_mut() =
        Some(Box::new(|windows| windows.app_writes(&plain("texto"))));
    assert_eq!(copy(&windows), copied("texto"));
    assert!(windows.has(&plain("antes")));
}

#[test]
fn a_copy_of_only_spaces_is_no_text() {
    let windows = FakeWindows::new();
    windows.copies(" \n ", 0);
    assert_eq!(copy(&windows), Ok(None));
    assert!(windows.has(&plain("antes")));
}

#[test]
fn a_copied_image_is_no_text_and_does_not_stay() {
    let windows = FakeWindows::new();
    windows.on_shortcut(|windows| windows.app_writes(&image()));
    assert_eq!(copy(&windows), Ok(None));
    assert!(windows.has(&plain("antes")));
}

#[test]
fn an_app_still_writing_is_waited_for() {
    let windows = FakeWindows::new();
    windows.on_shortcut(|windows| {
        windows.app_writes(&plain("texto"));
        windows
            .busy_until
            .set(windows.elapsed() + Duration::from_millis(200));
    });
    assert_eq!(copy(&windows), copied("texto"));
    assert!(windows.elapsed() >= Duration::from_millis(200));
    assert!(windows.has(&plain("antes")));
}

#[test]
fn a_write_after_the_user_left_the_window_is_not_the_copy() {
    let windows = FakeWindows::new();
    windows.on_shortcut(|windows| {
        windows.after(100, |windows| {
            windows.switch_to(window("Other", 11));
            windows.app_writes(&plain("do outro"));
        });
    });
    assert!(matches!(copy(&windows), Err(PlatformError::Failed { .. })));
    assert!(windows.has(&plain("do outro")));
}

#[test]
fn an_app_that_never_answers_costs_half_a_second() {
    let windows = FakeWindows::new();
    assert_eq!(copy(&windows), Ok(None));
    assert!(windows.elapsed() < Duration::from_millis(600));
    assert_eq!(windows.sequence.get(), 100);
}

#[test]
fn keys_that_fail_are_let_go_and_the_clipboard_goes_back_if_it_changed() {
    let windows = FakeWindows::new();
    windows.takes_keys.set(false);
    windows.after(0, |windows| windows.app_writes(&plain("seleção")));
    assert!(matches!(copy(&windows), Err(PlatformError::Failed { .. })));
    assert!(windows.has(&plain("antes")));
    let last = *windows.posted.borrow().last().unwrap();
    assert!(!last.down && last.key == 0x11, "Ctrl stayed down");
}

#[test]
fn a_clipboard_that_cannot_be_saved_is_not_used() {
    let windows = FakeWindows::new();
    windows.savable.set(false);
    windows.copies("texto", 0);
    assert!(matches!(copy(&windows), Err(PlatformError::Failed { .. })));
    assert!(windows.untouched());
}

#[test]
fn a_clipboard_open_by_another_app_is_waited_for_but_not_for_ever() {
    let windows = FakeWindows::new();
    windows.busy_until.set(Duration::from_millis(200));
    windows.copies("texto", 10);
    assert_eq!(copy(&windows), copied("texto"));

    let windows = FakeWindows::new();
    windows.busy_until.set(Duration::from_secs(60));
    assert!(matches!(copy(&windows), Err(PlatformError::Failed { .. })));
    assert!(windows.elapsed() < Duration::from_secs(1));
    assert!(windows.untouched());
}

#[test]
fn a_window_that_came_to_the_front_while_saving_gets_no_keys() {
    let windows = FakeWindows::new();
    *windows.after_saving.borrow_mut() =
        Some(Box::new(|windows| windows.switch_to(window("Other", 11))));
    assert!(matches!(copy(&windows), Err(PlatformError::Failed { .. })));
    assert!(windows.untouched());
}
