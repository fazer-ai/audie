use std::ops::Range;

use super::fake::{FakeMac, Node};
use crate::focus::surroundings;

fn field(text: &str, range: Range<usize>) -> Node {
    Node {
        text: text.encode_utf16().collect(),
        range: Ok(range),
        ..Node::default()
    }
}

fn around(node: Node) -> Option<(String, String)> {
    let mac = FakeMac::new();
    mac.focus(vec![node]);
    surroundings(&mac).map(|s| (s.before.into_exposed(), s.after.into_exposed()))
}

#[test]
fn text_on_each_side_of_the_selection() {
    assert_eq!(
        around(field("Olá 🍎 mundo", 7..10)),
        Some(("Olá 🍎 ".to_owned(), "do".to_owned()))
    );
}

#[test]
fn the_ends_of_the_field_are_empty_and_not_unknown() {
    let empty = Some((String::new(), String::new()));
    assert_eq!(around(field("", 0..0)), empty);
    assert_eq!(around(field("tudo", 0..4)), empty);
}

#[test]
fn a_long_text_is_cut_without_half_an_emoji() {
    let text = "🍎".repeat(300);
    let (before, after) = around(field(&text, 301..301)).unwrap();
    assert_eq!(before, "🍎".repeat(99));
    assert_eq!(after, "🍎".repeat(99));
}

#[test]
fn not_knowing_the_length_only_loses_what_follows() {
    let node = Node {
        knows_length: false,
        ..field("Olá mundo", 4..4)
    };
    assert_eq!(around(node), Some(("Olá ".to_owned(), String::new())));
}

#[test]
fn nothing_from_a_password_or_from_an_app_that_does_not_say() {
    let password = Node {
        subrole: "AXSecureTextField",
        ..field("segredo", 7..7)
    };
    assert_eq!(around(password), None);
    assert_eq!(around(Node::default()), None);
}
