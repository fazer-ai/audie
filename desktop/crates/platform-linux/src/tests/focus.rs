use std::time::Duration;

use super::fake::{FakeUbuntu, Object};
use crate::focus::{field, surroundings};
use crate::host::{Role, Silence, States};

fn around(ubuntu: &FakeUbuntu) -> Option<(String, String)> {
    let around = surroundings(ubuntu)?;
    Some((around.before.into_exposed(), around.after.into_exposed()))
}

fn sides(before: &str, after: &str) -> Option<(String, String)> {
    Some((before.to_owned(), after.to_owned()))
}

#[test]
fn the_field_is_looked_for_only_in_the_window_the_person_is_in() {
    let ubuntu = FakeUbuntu::with(Object {
        role: Role::Terminal,
        ..Object::field("$ ")
    });
    // An app before it whose field in a window at the back also says it is in focus.
    ubuntu.objects.borrow_mut().extend([
        Object::holding(&[5]),
        Object::holding(&[6]),
        Object {
            role: Role::Password,
            ..Object::field("")
        },
    ]);
    ubuntu.objects.borrow_mut()[0].children = vec![4, 1];
    assert_eq!(field(&ubuntu).map(|field| field.role), Ok(Role::Terminal));
}

#[test]
fn an_app_that_finds_its_own_focus_is_not_walked() {
    let ubuntu = FakeUbuntu::with(Object::default());
    ubuntu.objects.borrow_mut().push(Object {
        role: Role::Password,
        ..Object::default()
    });
    ubuntu.finds.set(Ok(Some(4)));
    assert_eq!(field(&ubuntu).map(|field| field.role), Ok(Role::Password));
}

#[test]
fn what_is_not_on_screen_is_not_searched() {
    let ubuntu = FakeUbuntu::with(Object {
        states: Ok(States::default()),
        ..Object::holding(&[4])
    });
    ubuntu.objects.borrow_mut().push(Object::field(""));
    assert_eq!(field(&ubuntu).err(), Some(Silence::Refused));
}

#[test]
fn a_tree_with_no_end_or_an_app_that_hangs_ends_the_search() {
    let endless = FakeUbuntu::with(Object::holding(&[3, 3]));
    assert_eq!(field(&endless).err(), Some(Silence::TimedOut));

    let slow = FakeUbuntu::with(Object::holding(&[3]));
    slow.slow.set(Duration::from_millis(100));
    assert_eq!(field(&slow).err(), Some(Silence::TimedOut));
    assert!(slow.elapsed() < Duration::from_secs(1));
}

#[test]
fn the_text_on_each_side_is_of_the_selection_or_of_the_cursor() {
    let ubuntu = FakeUbuntu::with(Object {
        caret: 4,
        ..Object::field("olá, mundo")
    });
    assert_eq!(around(&ubuntu), sides("olá,", " mundo"));

    let ubuntu = FakeUbuntu::with(Object::field("olá, mundo").selecting(0..4));
    assert_eq!(around(&ubuntu), sides("", " mundo"));
}

#[test]
fn a_cursor_that_makes_no_sense_or_a_password_says_nothing() {
    for (caret, role) in [(-1, Role::Other), (99, Role::Other), (2, Role::Password)] {
        let ubuntu = FakeUbuntu::with(Object {
            caret,
            role,
            ..Object::field("segredo")
        });
        assert_eq!(around(&ubuntu), None, "{caret} {role:?}");
    }
}

#[test]
fn in_a_rich_editor_only_text_next_to_the_cursor_counts() {
    // The cursor is next to a paragraph that is an object of its own.
    let ubuntu = FakeUbuntu::with(Object {
        caret: 1,
        ..Object::field("\u{FFFC}\u{FFFC}")
    });
    assert_eq!(around(&ubuntu), None);

    let ubuntu = FakeUbuntu::with(Object {
        caret: 6,
        ..Object::field("um \u{FFFC} e outro \u{FFFC}")
    });
    assert_eq!(around(&ubuntu), sides(" e", " outro "));
}
