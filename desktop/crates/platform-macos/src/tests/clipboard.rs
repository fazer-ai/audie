use std::time::Duration;

use audie_platform::PlatformError;
use audie_user_text::UserText;

use super::fake::{FakeMac, app, plain};
use crate::clipboard::Clipboard;
use crate::host::{Contents, Item, KeyEvent};

fn copy(mac: &FakeMac) -> Result<Option<String>, PlatformError> {
    let target = mac.front.borrow().clone().unwrap();
    let clipboard = Clipboard::default();
    let copied = clipboard.copy_from(mac, &target);
    clipboard.settle(mac);
    copied.map(|text| text.map(UserText::into_exposed))
}

fn image() -> Contents {
    Contents(vec![
        Item(vec![
            ("public.png".to_owned(), vec![1, 2]),
            ("public.tiff".to_owned(), vec![3]),
        ]),
        Item(vec![("public.file-url".to_owned(), vec![4])]),
    ])
}

#[test]
fn an_image_on_the_clipboard_survives_a_copy() {
    let mac = FakeMac::new();
    mac.clipboard.replace(image());
    mac.copies("texto", 30);
    assert_eq!(copy(&mac), Ok(Some("texto".to_owned())));
    assert!(mac.has(&image()));
}

#[test]
fn an_empty_clipboard_is_empty_again() {
    let mac = FakeMac::new();
    mac.clipboard.replace(Contents::default());
    mac.copies("texto", 30);
    assert_eq!(copy(&mac), Ok(Some("texto".to_owned())));
    assert!(mac.has(&Contents::default()));
}

#[test]
fn text_that_comes_after_the_clipboard_is_emptied_is_waited_for() {
    let mac = FakeMac::new();
    mac.on_shortcut(|mac| {
        mac.app_writes(&Contents::default());
        // The same write, finished later: the count does not move.
        mac.after(120, |mac| {
            mac.clipboard.replace(plain("texto"));
        });
    });
    assert_eq!(copy(&mac), Ok(Some("texto".to_owned())));
    assert!(mac.has(&plain("antes")));
}

#[test]
fn a_copied_image_is_no_text_and_does_not_stay() {
    let mac = FakeMac::new();
    mac.on_shortcut(|mac| mac.app_writes(&image()));
    assert_eq!(copy(&mac), Ok(None));
    assert!(mac.has(&plain("antes")));
}

#[test]
fn what_the_user_copies_meanwhile_is_neither_read_nor_replaced() {
    let mac = FakeMac::new();
    mac.on_shortcut(|mac| {
        mac.after(400, |mac| {
            mac.app_writes(&plain("seleção"));
            mac.app_writes(&plain("do usuário"));
        });
    });
    assert!(matches!(copy(&mac), Err(PlatformError::Failed { .. })));
    assert!(mac.has(&plain("do usuário")));
}

#[test]
fn an_app_that_writes_its_copy_twice_is_read_and_the_clipboard_goes_back() {
    // Claude Code in a terminal: once by the terminal and once by `pbcopy`.
    let mac = FakeMac::new();
    mac.on_shortcut(|mac| {
        mac.app_writes(&plain("seleção"));
        mac.app_writes(&plain("seleção"));
    });
    assert_eq!(copy(&mac), Ok(Some("seleção".to_owned())));
    assert!(mac.has(&plain("antes")));
}

#[test]
fn the_second_write_of_a_copy_is_expected_whenever_it_comes() {
    // Between two looks, after the text was read, and before there was any. The last ones are of an app
    // that takes long to write the first.
    for (at, first, second) in [
        (0, "seleção", 15),
        (0, "seleção", 120),
        (0, "", 45),
        (240, "seleção", 60),
        (600, "seleção", 120),
        (600, "", 45),
    ] {
        let mac = FakeMac::new();
        mac.on_shortcut(move |mac| {
            mac.after(at, move |mac| {
                mac.app_writes(&plain(first));
                mac.after(second, |mac| mac.app_writes(&plain("seleção")));
            });
        });
        assert_eq!(copy(&mac), Ok(Some("seleção".to_owned())));
        assert!(mac.has(&plain("antes")), "{at} {first:?} {second}");
    }
}

#[test]
fn another_text_right_after_the_copy_stays() {
    let mac = FakeMac::new();
    mac.copies("seleção", 10);
    mac.after(150, |mac| mac.app_writes(&plain("do usuário")));
    assert_eq!(copy(&mac), Ok(Some("seleção".to_owned())));
    assert!(mac.has(&plain("do usuário")));
}

#[test]
fn text_written_right_as_the_copy_is_read_is_not_taken() {
    let mac = FakeMac::new();
    mac.on_shortcut(|mac| mac.app_writes(&Contents::default()));
    mac.after(290, |mac| {
        *mac.during_text.borrow_mut() = Some(Box::new(|mac| mac.app_writes(&plain("do usuário"))));
    });
    assert!(matches!(copy(&mac), Err(PlatformError::Failed { .. })));
    assert!(mac.has(&plain("do usuário")));
}

#[test]
fn a_write_after_the_user_left_the_app_is_not_the_copy() {
    let mac = FakeMac::new();
    mac.on_shortcut(|mac| {
        mac.after(100, |mac| {
            mac.switch_to(app("com.other", 11));
            mac.app_writes(&plain("do outro"));
        });
    });
    assert!(matches!(copy(&mac), Err(PlatformError::Failed { .. })));
    assert!(mac.has(&plain("do outro")));
}

#[test]
fn an_app_that_never_answers_costs_a_second() {
    let mac = FakeMac::new();
    assert_eq!(copy(&mac), Ok(None));
    assert!(mac.elapsed() < Duration::from_millis(1_100));
    assert_eq!(mac.count.get(), 100);
}

#[test]
fn a_key_that_fails_after_the_copy_still_gives_the_clipboard_back() {
    let mac = FakeMac::new();
    mac.on_shortcut(|mac| mac.app_writes(&plain("seleção")));
    // Command, C down, and then C up fails.
    mac.fails_at.set(Some(2));
    assert!(matches!(copy(&mac), Err(PlatformError::Failed { .. })));
    assert!(mac.has(&plain("antes")));
    let last = *mac.posted.borrow().last().unwrap();
    assert!(!last.down && !last.command, "Command stayed down");
}

#[test]
fn the_shortcut_is_command_with_the_key_of_the_layout() {
    let mac = FakeMac::new();
    copy(&mac).unwrap();
    let key = |code, down, command| KeyEvent {
        code,
        down,
        command,
    };
    assert_eq!(
        *mac.posted.borrow(),
        [
            key(55, true, true),
            key(34, true, true),
            key(34, false, true),
            key(55, false, false),
        ]
    );

    let mac = FakeMac::new();
    mac.knows_layout.set(false);
    copy(&mac).unwrap();
    assert_eq!(mac.posted.borrow()[1], key(8, true, true));
}

#[test]
fn keys_wait_for_the_shortcut_to_be_released_but_not_for_ever() {
    let mac = FakeMac::new();
    mac.modifiers_held.set(true);
    mac.after(250, |mac| mac.modifiers_held.set(false));
    mac.on_shortcut(|mac| {
        assert!(!mac.modifiers_held.get());
        assert!(mac.elapsed() < Duration::from_millis(300));
    });
    copy(&mac).unwrap();

    let mac = FakeMac::new();
    mac.modifiers_held.set(true);
    mac.copies("texto", 10);
    assert_eq!(copy(&mac), Ok(Some("texto".to_owned())));
}

#[test]
fn a_clipboard_that_cannot_be_saved_is_not_used() {
    let mac = FakeMac::new();
    mac.readable.set(false);
    mac.copies("texto", 0);
    assert!(matches!(copy(&mac), Err(PlatformError::Failed { .. })));
    assert!(mac.posted.borrow().is_empty());
}

#[test]
fn a_write_in_the_middle_of_saving_is_saved_too() {
    let mac = FakeMac::new();
    *mac.during_snapshot.borrow_mut() = Some(Box::new(|mac| mac.app_writes(&plain("novo"))));
    mac.copies("texto", 10);
    assert_eq!(copy(&mac), Ok(Some("texto".to_owned())));
    assert!(mac.has(&plain("novo")));
}
