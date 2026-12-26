use audie_platform::Surroundings;
use audie_user_text::UserText;

use super::fake::{FakeWindows, Node};
use crate::focus::surroundings;
use crate::host::Silence;

#[test]
fn both_sides_of_the_cursor_come_with_our_line_ends() {
    let windows = FakeWindows::new();
    windows.focus(vec![Node {
        around: Ok(("um\r\ndois ", " três\r")),
        ..Node::default()
    }]);
    assert_eq!(
        surroundings(&windows),
        Some(Surroundings {
            before: UserText::new("um\ndois "),
            after: UserText::new(" três\n"),
        })
    );
}

#[test]
fn a_password_field_has_no_surroundings() {
    for password in [Ok(true), Err(Silence::Unknown)] {
        let windows = FakeWindows::new();
        windows.focus(vec![Node {
            password,
            around: Ok(("segredo", "")),
            ..Node::default()
        }]);
        assert_eq!(surroundings(&windows), None);
    }
}

#[test]
fn a_field_that_does_not_say_has_none_either() {
    assert_eq!(surroundings(&FakeWindows::new()), None);
}
