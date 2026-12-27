use std::time::Duration;

use audie_platform::PlatformError;
use audie_user_text::UserText;

use super::fake::{FakeUbuntu, IMAGE, Object, item, plain};
use crate::clipboard::Clipboard;
use crate::host::{Chord, Contents, Keyboard, Silence, Which};

fn paste(ubuntu: &FakeUbuntu, clipboard: &Clipboard, text: &str) -> Result<(), PlatformError> {
    clipboard.paste(ubuntu, Chord::ShiftInsert, &UserText::new(text), || Ok(()))
}

fn ready() -> (FakeUbuntu, Clipboard) {
    let ubuntu = FakeUbuntu::with(Object::field(""));
    ubuntu.open().unwrap();
    (ubuntu, Clipboard::default())
}

#[test]
fn a_slow_app_still_finds_the_dictation_and_then_everything_goes_back() {
    let (ubuntu, clipboard) = ready();
    let before = Contents(vec![item(1, b"antes"), item(IMAGE, &[0, 159, 146])]);
    ubuntu.app_writes(Which::Clipboard, before.clone());
    paste(&ubuntu, &clipboard, "ditado").unwrap();
    assert!(ubuntu.elapsed() < Duration::from_millis(100), "it waited");
    ubuntu.after(900, |ubuntu| {
        assert_eq!(ubuntu.read_text(Which::Clipboard), "ditado");
    });
    clipboard.settle(&ubuntu);
    assert!(ubuntu.on(Which::Clipboard) == before);
    assert!(ubuntu.on(Which::Primary) == plain("velho"));
    assert!(ubuntu.elapsed() >= Duration::from_secs(1));
}

#[test]
fn what_the_person_copies_after_the_paste_stays() {
    let (ubuntu, clipboard) = ready();
    paste(&ubuntu, &clipboard, "ditado").unwrap();
    ubuntu.after(300, |ubuntu| {
        ubuntu.app_writes(Which::Clipboard, plain("da pessoa"));
    });
    clipboard.settle(&ubuntu);
    assert_eq!(ubuntu.read_text(Which::Clipboard), "da pessoa");
    assert_eq!(ubuntu.read_text(Which::Primary), "velho");
}

#[test]
fn a_second_dictation_does_not_take_the_first_for_the_persons_copy() {
    let (ubuntu, clipboard) = ready();
    paste(&ubuntu, &clipboard, "ditado").unwrap();
    ubuntu.after(900, |ubuntu| {
        assert_eq!(ubuntu.read_text(Which::Clipboard), "ditado");
    });
    paste(&ubuntu, &clipboard, "segundo").unwrap();
    assert_eq!(ubuntu.read_text(Which::Clipboard), "segundo");
    clipboard.settle(&ubuntu);
    assert_eq!(ubuntu.read_text(Which::Clipboard), "antes");
}

#[test]
fn settling_again_does_not_write_again() {
    let (ubuntu, clipboard) = ready();
    paste(&ubuntu, &clipboard, "ditado").unwrap();
    clipboard.settle(&ubuntu);
    let elapsed = ubuntu.elapsed();
    ubuntu.app_writes(Which::Clipboard, plain("da pessoa"));
    clipboard.settle(&ubuntu);
    assert_eq!(ubuntu.read_text(Which::Clipboard), "da pessoa");
    assert_eq!(ubuntu.elapsed(), elapsed);
}

#[test]
fn an_app_that_ends_leaves_time_for_its_copy_to_be_taken() {
    let (ubuntu, clipboard) = ready();
    clipboard.close(&ubuntu);
    assert_eq!(ubuntu.elapsed(), Duration::ZERO);
    paste(&ubuntu, &clipboard, "ditado").unwrap();
    clipboard.settle(&ubuntu);
    let given_back = ubuntu.elapsed();
    clipboard.close(&ubuntu);
    assert_eq!(ubuntu.read_text(Which::Clipboard), "antes");
    assert!(ubuntu.elapsed() > given_back);
}

#[test]
fn keys_that_fail_give_the_clipboard_back_at_once() {
    let (ubuntu, clipboard) = ready();
    ubuntu.keys_work.set(false);
    assert!(paste(&ubuntu, &clipboard, "ditado").is_err());
    assert_eq!(ubuntu.read_text(Which::Clipboard), "antes");
    assert_eq!(ubuntu.read_text(Which::Primary), "velho");
}

#[test]
fn a_clipboard_that_cannot_be_saved_is_not_written_over() {
    let (ubuntu, clipboard) = ready();
    ubuntu.readable.set(Err(Silence::TimedOut));
    assert!(paste(&ubuntu, &clipboard, "ditado").is_err());
    assert!(ubuntu.pressed.borrow().is_empty());
    assert!(ubuntu.on(Which::Clipboard) == plain("antes"));
}

#[test]
fn the_keys_of_the_shortcut_are_let_go_first() {
    let (ubuntu, clipboard) = ready();
    ubuntu.modifiers_held.set(true);
    ubuntu.after(200, |ubuntu| {
        assert!(ubuntu.pressed.borrow().is_empty());
        ubuntu.modifiers_held.set(false);
    });
    paste(&ubuntu, &clipboard, "ditado").unwrap();
    assert!(ubuntu.elapsed() < Duration::from_millis(300));

    // Whoever never lets go gets the text anyway.
    ubuntu.modifiers_held.set(true);
    paste(&ubuntu, &clipboard, "ditado").unwrap();
    assert_eq!(ubuntu.pressed.borrow().len(), 2);
}
