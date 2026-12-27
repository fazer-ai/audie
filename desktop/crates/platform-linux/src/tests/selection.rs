use audie_platform::PlatformError;

use super::fake::{FakeUbuntu, Object, plain};
use crate::host::{Contents, Role, Silence, Which};
use crate::selection::read;

fn read_text(ubuntu: &FakeUbuntu) -> Result<String, PlatformError> {
    read(ubuntu).map(|selection| selection.text.into_exposed())
}

/// The text of a page is in other objects.
const PAGE: &str = "\u{FFFC}\u{FFFC}";

fn browser(text: &'static str) -> Object {
    Object {
        toolkit: "Chromium",
        ..Object::field(text)
    }
}

#[test]
fn the_text_comes_as_the_app_put_it_and_not_as_it_describes_it() {
    // Firefox glues the paragraphs, and Chromium loses the end when there are emoji.
    let ubuntu = FakeUbuntu::with(Object {
        toolkit: "Gecko",
        ..Object::field("umdois 🍎 trê").selecting(0..12)
    });
    ubuntu.app_writes(Which::Primary, plain("um\n\ndois 🍎 três"));
    let selection = read(&ubuntu).unwrap();
    assert_eq!(selection.text.expose(), "um\n\ndois 🍎 três");
    assert_eq!(selection.process, Some(77));
}

#[test]
fn text_left_by_another_app_is_not_taken_for_the_selection() {
    let ubuntu = FakeUbuntu::with(browser("novo texto").selecting(0..4));
    assert_eq!(read_text(&ubuntu), Ok("novo".to_owned()));

    let ubuntu = FakeUbuntu::with(Object::field("nada selecionado"));
    assert_eq!(read_text(&ubuntu), Err(PlatformError::NothingSelected));
}

#[test]
fn an_app_whose_word_is_not_good_does_not_stop_the_reading() {
    let code = browser("");
    let page = browser(PAGE).selecting(0..2);
    let no_text = Object {
        text: None,
        ..Object::field("")
    };
    let writer = Object {
        toolkit: "LibreOffice",
        ..Object::field("um parágrafo")
    };
    for field in [code, page, no_text, writer] {
        let ubuntu = FakeUbuntu::with(field);
        assert_eq!(read_text(&ubuntu), Ok("velho".to_owned()));
    }
}

#[test]
fn with_nothing_in_focus_the_last_selection_is_read() {
    let ubuntu = FakeUbuntu::with(Object::default());
    assert_eq!(read_text(&ubuntu), Ok("velho".to_owned()));
    ubuntu.app_writes(Which::Primary, Contents::default());
    assert_eq!(read_text(&ubuntu), Err(PlatformError::NothingSelected));
    ubuntu.app_writes(Which::Primary, plain("  \n"));
    assert_eq!(read_text(&ubuntu), Err(PlatformError::NothingSelected));
}

#[test]
fn a_password_field_is_never_read() {
    let ubuntu = FakeUbuntu::with(Object {
        role: Role::Password,
        ..Object::field("••••").selecting(0..4)
    });
    assert_eq!(read_text(&ubuntu), Err(PlatformError::Protected));
}

#[test]
fn text_that_gtk_does_not_put_on_the_primary_selection_may_be_hidden() {
    for primary in [plain("velho"), Contents::default()] {
        let ubuntu = FakeUbuntu::with(Object::field("segredo").selecting(0..7));
        ubuntu.app_writes(Which::Primary, primary);
        assert_eq!(read_text(&ubuntu), Err(PlatformError::NothingSelected));
    }
}

#[test]
fn with_no_x_server_the_field_still_answers() {
    let ubuntu = FakeUbuntu::with(browser("novo texto").selecting(0..4));
    ubuntu.readable.set(Err(Silence::Refused));
    assert_eq!(read_text(&ubuntu), Ok("novo".to_owned()));

    let ubuntu = FakeUbuntu::with(browser(PAGE));
    ubuntu.readable.set(Err(Silence::TimedOut));
    assert_eq!(read_text(&ubuntu), Err(PlatformError::TimedOut));
}

#[test]
fn reading_does_not_touch_the_clipboard_or_the_keyboard() {
    let ubuntu = FakeUbuntu::with(browser(PAGE));
    read(&ubuntu).unwrap();
    assert!(ubuntu.pressed.borrow().is_empty());
    assert_eq!(ubuntu.read_text(Which::Clipboard), "antes");
}
