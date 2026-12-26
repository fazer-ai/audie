use audie_platform::{PlatformError, SendKey};
use audie_user_text::UserText;

use super::fake::{FakeUbuntu, Object};
use crate::clipboard::Clipboard;
use crate::host::{Chord, Role, Which};
use crate::insertion::insert;

fn dictate(ubuntu: &FakeUbuntu) -> Result<(), PlatformError> {
    insert(
        ubuntu,
        &Clipboard::default(),
        &UserText::new("ditado"),
        None,
    )
}

#[test]
fn a_text_field_gets_ctrl_v_and_keeps_its_selection() {
    let ubuntu = FakeUbuntu::with(Object::field("texto"));
    dictate(&ubuntu).unwrap();
    assert_eq!(*ubuntu.pressed.borrow(), [Chord::CtrlV]);
    assert_eq!(ubuntu.read_text(Which::Clipboard), "ditado");
    // Taking this one away deselects what the dictation should replace.
    assert_eq!(ubuntu.read_text(Which::Primary), "velho");
}

#[test]
fn a_terminal_gets_its_own_keys() {
    let ubuntu = FakeUbuntu::with(Object {
        role: Role::Terminal,
        ..Object::field("$ ")
    });
    dictate(&ubuntu).unwrap();
    assert_eq!(*ubuntu.pressed.borrow(), [Chord::CtrlShiftV]);
    assert_eq!(ubuntu.read_text(Which::Primary), "velho");
}

#[test]
fn an_app_that_does_not_say_gets_keys_that_work_in_a_terminal_too() {
    let not_text = Object {
        text: None,
        ..Object::field("")
    };
    for field in [not_text, Object::default()] {
        let ubuntu = FakeUbuntu::with(field);
        dictate(&ubuntu).unwrap();
        assert_eq!(*ubuntu.pressed.borrow(), [Chord::ShiftInsert]);
        assert_eq!(ubuntu.read_text(Which::Clipboard), "ditado");
        assert_eq!(ubuntu.read_text(Which::Primary), "ditado");
    }
}

#[test]
fn a_password_field_gets_nothing() {
    let ubuntu = FakeUbuntu::with(Object {
        role: Role::Password,
        ..Object::field("")
    });
    assert_eq!(dictate(&ubuntu), Err(PlatformError::Protected));
    assert!(ubuntu.pressed.borrow().is_empty());
    assert_eq!(ubuntu.read_text(Which::Clipboard), "antes");
}

#[test]
fn without_the_permission_nothing_is_written() {
    let ubuntu = FakeUbuntu::with(Object::field(""));
    ubuntu.allowed.set(false);
    assert_eq!(dictate(&ubuntu), Err(PlatformError::NotAllowed));
    assert_eq!(ubuntu.read_text(Which::Clipboard), "antes");
}

#[test]
fn the_permission_to_type_is_given_back_whatever_happens() {
    let ubuntu = FakeUbuntu::with(Object::field(""));
    dictate(&ubuntu).unwrap();
    assert!(!ubuntu.open.get());
    ubuntu.keys_work.set(false);
    assert!(dictate(&ubuntu).is_err());
    assert!(!ubuntu.open.get());
}

#[test]
fn no_text_does_nothing() {
    let ubuntu = FakeUbuntu::with(Object::field(""));
    ubuntu.allowed.set(false);
    insert(&ubuntu, &Clipboard::default(), &UserText::default(), None).unwrap();
}

#[test]
fn the_key_that_sends_goes_after_the_text() {
    let ubuntu = FakeUbuntu::with(Object::field("texto"));
    let text = UserText::new("ditado");
    let send = Some(SendKey::ModifierEnter);
    insert(&ubuntu, &Clipboard::default(), &text, send).unwrap();
    assert_eq!(*ubuntu.pressed.borrow(), [Chord::CtrlV, Chord::CtrlEnter]);
}
