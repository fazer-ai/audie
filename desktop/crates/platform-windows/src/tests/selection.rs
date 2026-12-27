use std::time::Duration;

use audie_platform::{PlatformError, Selection};
use audie_user_text::UserText;

use super::fake::{FakeWindows, HIGH, Node, plain, window};
use crate::clipboard::Clipboard;
use crate::host::{Integrity, Silence};
use crate::keys::{C, INSERT};
use crate::selection::read;

fn read_once(windows: &FakeWindows) -> Result<Selection, PlatformError> {
    read(windows, &Clipboard::default())
}

fn text(result: Result<Selection, PlatformError>) -> (String, Option<u32>) {
    let selection = result.unwrap();
    (selection.text.into_exposed(), selection.process)
}

fn selected(text: &'static str) -> Node {
    Node {
        selected: Ok(text),
        ..Node::default()
    }
}

#[test]
fn automation_answers_without_touching_the_clipboard() {
    let windows = FakeWindows::new();
    windows.focus(vec![selected(" oi ")]);
    assert_eq!(text(read_once(&windows)), (" oi ".to_owned(), Some(1000)));
    assert!(windows.untouched());
    assert_eq!(windows.elapsed(), Duration::ZERO);
}

#[test]
fn the_document_answers_for_a_link_in_focus() {
    let windows = FakeWindows::new();
    windows.focus(vec![
        Node::default(),
        Node {
            selected: Err(Silence::Unknown),
            ..Node::default()
        },
        selected("da página"),
    ]);
    assert_eq!(text(read_once(&windows)).0, "da página");
}

#[test]
fn lines_come_with_our_ends_and_without_the_filling_of_a_terminal() {
    let windows = FakeWindows::new();
    windows.focus(vec![selected("um    \r\ndois\u{fffc}  \rtrês\n\nquatro ")]);
    assert_eq!(text(read_once(&windows)).0, "um\ndois\ntrês\n\nquatro ");
}

#[test]
fn a_page_in_firefox_is_copied_because_its_paragraphs_come_glued() {
    let windows = FakeWindows::new();
    windows.focus(vec![Node {
        framework: "Gecko",
        ..selected("fim.Linha")
    }]);
    windows.copies("fim.\r\n\r\nLinha", 10);
    assert_eq!(text(read_once(&windows)).0, "fim.\n\nLinha");
}

#[test]
fn a_password_is_never_read_nor_copied() {
    for framework in ["Win32", "Gecko"] {
        let windows = FakeWindows::new();
        windows.focus(vec![Node {
            framework,
            password: Ok(true),
            ..selected("segredo")
        }]);
        assert_eq!(read_once(&windows), Err(PlatformError::Protected));
        assert!(windows.untouched());
    }
}

#[test]
fn an_app_that_says_nothing_is_selected_is_copied_from_all_the_same() {
    let windows = FakeWindows::new();
    windows.copies("copiado", 80);
    assert_eq!(text(read_once(&windows)), ("copiado".to_owned(), Some(10)));
    assert!(windows.has(&plain("antes")));
}

#[test]
fn an_app_that_hangs_is_asked_once_and_reported_as_such() {
    let windows = FakeWindows::new();
    let hung = Node {
        selected: Err(Silence::TimedOut),
        ..Node::default()
    };
    windows.focus(vec![hung.clone(), hung]);
    assert_eq!(read_once(&windows), Err(PlatformError::TimedOut));
    assert_eq!(windows.asked.get(), 1);
}

#[test]
fn an_app_too_slow_for_automation_can_still_be_copied_from() {
    let windows = FakeWindows::new();
    windows.is_silent(Silence::TimedOut);
    windows.copies("copiado", 80);
    assert_eq!(text(read_once(&windows)).0, "copiado");
}

#[test]
fn a_picture_alone_is_no_text() {
    let windows = FakeWindows::new();
    windows.focus(vec![selected("\u{fffc}"), selected("em volta")]);
    assert_eq!(text(read_once(&windows)).0, "em volta");
}

#[test]
fn nothing_selected_leaves_the_clipboard_alone() {
    let windows = FakeWindows::new();
    assert_eq!(read_once(&windows), Err(PlatformError::NothingSelected));
    assert_eq!(windows.sequence.get(), 100);
}

#[test]
fn a_terminal_is_never_sent_the_keys_that_would_stop_its_program() {
    for class in ["ConsoleWindowClass", "CASCADIA_HOSTING_WINDOW_CLASS"] {
        let windows = FakeWindows::new();
        windows.switch_to(window(class, 10));
        assert_eq!(read_once(&windows), Err(PlatformError::NothingSelected));
        windows.is_silent(Silence::TimedOut);
        assert_eq!(read_once(&windows), Err(PlatformError::TimedOut));
        assert!(windows.untouched());

        windows.focus(vec![selected("do terminal")]);
        assert_eq!(text(read_once(&windows)).0, "do terminal");
    }
}

#[test]
fn an_editor_with_a_terminal_inside_is_copied_from_without_stopping_its_program() {
    for (class, program, key) in [
        ("Chrome_WidgetWin_1", Some("Code.exe"), INSERT),
        ("Chrome_WidgetWin_1", None, INSERT),
        ("SunAwtFrame", Some("idea64.exe"), INSERT),
        ("Chrome_WidgetWin_1", Some("Chrome.exe"), C),
        ("Notepad", Some("notepad.exe"), C),
    ] {
        let windows = FakeWindows::new();
        windows.switch_to(window(class, 10));
        windows.program.set(program);
        windows.copies("copiado", 700);
        assert_eq!(text(read_once(&windows)).0, "copiado");
        assert!(windows.has(&plain("antes")));
        let posted = windows.posted.borrow();
        assert!(posted.iter().any(|stroke| stroke.key == key), "{class}");
    }
}

#[test]
fn an_app_opened_as_administrator_is_not_allowed() {
    for integrity in [Integrity::Level(HIGH), Integrity::Refused] {
        let windows = FakeWindows::new();
        windows.integrity.borrow_mut().insert(10, integrity);
        assert_eq!(read_once(&windows), Err(PlatformError::NotAllowed));
        assert!(windows.untouched());
        assert_eq!(windows.asked.get(), 0);
    }
}

#[test]
fn an_app_whose_level_is_the_same_or_not_known_is_read() {
    for (integrity, ours) in [
        (Integrity::Level(HIGH), Some(HIGH)),
        (Integrity::Level(HIGH), None),
        (Integrity::Unknown, Some(HIGH)),
    ] {
        let windows = FakeWindows::new();
        windows.integrity.borrow_mut().insert(10, integrity);
        windows.own_integrity.set(ours);
        windows.focus(vec![selected("oi")]);
        assert_eq!(text(read_once(&windows)).0, "oi");
    }
}

#[test]
fn with_no_window_in_front_there_is_nothing_to_read() {
    let windows = FakeWindows::new();
    *windows.front.borrow_mut() = None;
    assert_eq!(read_once(&windows), Err(PlatformError::NothingSelected));
}

#[test]
fn the_text_is_not_in_what_gets_logged() {
    let windows = FakeWindows::new();
    windows.copies("segredo", 0);
    let shown = format!("{:?} {:?}", read_once(&windows), windows.clipboard.borrow());
    assert!(shown.contains(&format!("{:?}", UserText::new("segredo"))));
    assert!(!shown.contains("segredo"), "{shown}");
    // "antes", as the bytes of its first letters.
    assert!(!shown.contains("97, 0, 110"), "{shown}");
}
