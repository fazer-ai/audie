use std::ops::Range;
use std::time::{Duration, Instant};

use audie_inplace::space::{Physical, Rect};
use audie_inplace::{SurfaceError, TextSurface};

use super::super::{Computer, UiaElement};
use super::hidden::{Hidden, turn};
use crate::face::Face;
use crate::host::{Desktop, Element, Window};
use crate::locate::{Located, find};
use crate::surface::Surface;

const TEXT: &str = "Olá, São Paulo às 14h30.\r\n\r\nUma família 👍🏽 lê: ação e coração.";

pub fn locate_in(
    window: Window,
    control: Window,
    computer: &Computer,
    text: &str,
) -> Option<Located<UiaElement>> {
    let element = computer.automation.of_window(control.handle()).unwrap();
    find(element, window, text, &|| false).unwrap()
}

/// The words of a text with their places in UTF-16.
fn words(text: &str) -> Vec<(Range<u32>, &str)> {
    let mut at = 0;
    text.split_inclusive(char::is_whitespace)
        .filter_map(|piece| {
            let word = piece.trim_end();
            let from = at;
            at += piece.encode_utf16().count() as u32;
            let to = from + word.encode_utf16().count() as u32;
            (!word.is_empty()).then_some((from..to, word))
        })
        .collect()
}

fn every_word_is_placed(class: &'static str) {
    let _turn = turn();
    let app = Hidden::open(class, TEXT);
    let computer = Computer::open().unwrap();
    let located =
        locate_in(app.window, app.control, &computer, TEXT).expect("the selection is not found");
    println!(
        "{class}: framework {:?}, class {:?}, frame {:?}, scale {:?}",
        located.element.framework(),
        located.element.class(),
        located.element.frame(),
        computer.scale(app.window)
    );
    let surface = Surface::new(computer, located);
    let window = surface.window();
    assert!(window.onscreen);
    let frame = window.frame.unwrap();
    let mut before: Option<Rect<Physical>> = None;
    for (range, word) in words(TEXT) {
        let started = Instant::now();
        assert_eq!(surface.string(range.clone()).unwrap(), word);
        let rect = surface.bounds(range.clone()).unwrap();
        println!(
            "{word}: {rect:?}, {:?}, in {:?}",
            surface.font(range),
            started.elapsed()
        );
        assert!(!rect.is_empty() && frame.intersects(&rect), "{rect:?}");
        assert!(rect.h >= 20.0, "{rect:?}");
        if let Some(before) = before {
            let same_line = before.y == rect.y && rect.x >= before.max_x();
            assert!(same_line || rect.y >= before.max_y(), "{rect:?}");
        }
        before = Some(rect);
    }
    let font = surface.font(0..3).unwrap();
    assert_eq!(Face::from_name(&font.name).unwrap().family, "Consolas");
}

// Over SSH the control only answers with its value and not with its text. With somebody at the
// computer, Notepad was seen to answer.
#[test]
#[ignore = "needs a desktop: cargo test -p audie-inplace-windows -- --ignored"]
fn every_word_of_an_edit_control_is_placed() {
    every_word_is_placed("EDIT");
}

#[test]
fn every_word_of_a_rich_edit_is_placed() {
    every_word_is_placed("RICHEDIT50W");
}

#[test]
fn another_text_is_not_found() {
    let _turn = turn();
    let app = Hidden::open("RICHEDIT50W", TEXT);
    let computer = Computer::open().unwrap();
    assert!(locate_in(app.window, app.control, &computer, "outro texto").is_none());
}

#[test]
fn an_app_that_hangs_is_not_waited_for() {
    let _turn = turn();
    let app = Hidden::open("RICHEDIT50W", TEXT);
    let computer = Computer::open().unwrap();
    let located = locate_in(app.window, app.control, &computer, TEXT).unwrap();
    let surface = Surface::new(computer, located);
    app.hang();
    let started = Instant::now();
    let answer = surface.bounds(0..3);
    let took = started.elapsed();
    app.answer();
    println!("{answer:?} in {took:?}");
    assert_eq!(answer, Err(SurfaceError::Failed));
    assert!(took < Duration::from_secs(1), "{took:?}");
}

#[test]
fn a_window_that_closed_is_gone() {
    let _turn = turn();
    let app = Hidden::open("RICHEDIT50W", TEXT);
    let computer = Computer::open().unwrap();
    let located = locate_in(app.window, app.control, &computer, TEXT).unwrap();
    let surface = Surface::new(computer, located);
    drop(app);
    assert!(!surface.window().onscreen);
    let answer = surface.bounds(0..3);
    println!("{answer:?}");
    assert!(answer.is_err());
}

#[test]
fn clients_can_be_made_at_the_same_time() {
    std::thread::scope(|scope| {
        for _ in 0..6 {
            scope.spawn(|| drop(Computer::open().unwrap()));
        }
    });
}
