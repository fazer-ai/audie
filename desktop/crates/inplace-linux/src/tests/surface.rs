use std::time::Duration;

use audie_inplace::space::{Rect, Stage};
use audie_inplace::{SurfaceError, TextSurface};

use super::fake::{Fake, Object, WINDOW, node};
use crate::host::Silence;
use crate::panel::Source;
use crate::surface::AppText;

/// "dia" is letters 4 to 7.
const TEXT: &str = "bom dia";

fn app(name: &str, toolkit: &str) -> Fake {
    let fake = Fake::with_app(name, toolkit);
    fake.change("app/frame", |o| o.children = vec![node("app/text")]);
    let text = Object {
        viewport: true,
        extents: Rect::new(20.0, 40.0, 700.0, 500.0),
        ..Object::selected(TEXT).focused().at(30.0, 60.0)
    };
    fake.put("app/text", &[], text);
    fake
}

fn browser() -> Fake {
    app("Firefox", "Gecko")
}

fn open(fake: Fake) -> AppText<Fake> {
    let text = AppText::find(fake, None, TEXT).unwrap();
    text.bounds_context();
    text
}

fn dia() -> Rect<Stage> {
    // The window at (100, 50), the text at (30, 60) in it, and four letters before.
    Rect::new(170.0, 110.0, 30.0, 16.0)
}

#[test]
fn a_word_is_placed_and_read_from_the_app() {
    let text = open(browser());
    assert_eq!(text.bounds(4..7), Ok(dia()));
    assert_eq!(text.string(4..7), Ok("dia".to_owned()));
}

#[test]
fn a_range_of_gtk_4_is_its_first_and_last_letter() {
    let mut fake = app("gnome-text-editor", "GTK");
    fake.apps[1].1.gtk4 = true;
    assert_eq!(open(fake).bounds(4..7), Ok(dia()));
}

#[test]
fn a_word_in_two_objects_takes_the_room_of_both() {
    let fake = browser();
    fake.put(
        "app/text",
        &["app/bold"],
        Object::selected("bom di\u{fffc}").focused().at(30.0, 60.0),
    );
    fake.put("app/bold", &[], Object::selected("a").at(90.0, 60.0));
    let text = open(fake);
    assert_eq!(text.bounds(4..7), Ok(dia()));
    assert_eq!(text.string(4..7), Ok("dia".to_owned()));
}

#[test]
fn what_shows_is_the_window_cut_by_what_scrolls() {
    let text = open(browser());
    let bounds = text.bounds_context();
    assert_eq!(bounds.visible, Some(Rect::new(120.0, 90.0, 700.0, 500.0)));
    assert_eq!(bounds.screens, [Rect::new(0.0, 0.0, 1600.0, 1000.0)]);
}

#[test]
fn firefox_counts_objects_and_words_in_different_units() {
    let visible = |name, toolkit| {
        let mut fake = app(name, toolkit);
        fake.scale = 1.25;
        let text = open(fake);
        assert_eq!(text.bounds(4..7), Ok(Rect::new(156.0, 98.0, 24.0, 12.8)));
        text.bounds_context().visible
    };
    let logical = Rect::new(120.0, 90.0, 700.0, 500.0);
    assert_eq!(visible("Firefox", "Gecko"), Some(logical));
    let pixels = Rect::new(116.0, 82.0, 560.0, 400.0);
    assert_eq!(visible("Google Chrome", "Chromium"), Some(pixels));
}

#[test]
fn only_the_windows_above_cover_it() {
    let fake = browser();
    fake.change("shell/group", |o| {
        o.children.insert(1, node("shell/below"));
        o.children.push(node("shell/above"));
        o.children.push(node("shell/away"));
        o.children.push(node("shell/minimized"));
    });
    let over = Rect::new(150.0, 100.0, 200.0, 200.0);
    fake.move_window("shell/below", over);
    fake.move_window("shell/above", over);
    fake.move_window("shell/away", Rect::new(1000.0, 50.0, 200.0, 200.0));
    fake.move_window("shell/minimized", over);
    fake.change("shell/minimized", |o| o.states.showing = false);
    let window = open(fake).window();
    assert!(window.onscreen);
    assert_eq!(window.occluders, [over]);
}

#[test]
fn a_window_that_moves_takes_its_words_with_it() {
    let text = open(browser());
    text.host()
        .move_window(WINDOW, Rect::new(140.0, 60.0, 800.0, 600.0));
    let window = text.window();
    assert_eq!(window.frame, Some(Rect::new(140.0, 60.0, 800.0, 600.0)));
    assert_eq!(text.bounds(4..7), Ok(Rect::new(210.0, 120.0, 30.0, 16.0)));
    let source = *text.window_ref().get::<Source>().unwrap();
    assert_eq!(Some(source.frame), window.frame);
}

#[test]
fn the_app_is_asked_its_size_only_when_the_window_changes_it() {
    let text = open(app("gedit", "gtk"));
    let sizes = || {
        let calls = text.host().calls.borrow();
        calls.iter().filter(|c| **c == "extents").count()
    };
    let before = sizes();
    text.window();
    // The window of the Shell alone.
    assert_eq!(sizes() - before, 1);
    text.host()
        .move_window(WINDOW, Rect::new(100.0, 50.0, 850.0, 650.0));
    text.window();
    assert_eq!(sizes() - before, 3);
    // The app is 50 smaller than its window now: a shadow of 25 on each side.
    assert_eq!(text.bounds(4..7), Ok(Rect::new(195.0, 135.0, 30.0, 16.0)));
}

#[test]
fn a_minimized_window_is_off_screen() {
    let text = open(browser());
    text.host().change("shell/group", |o| {
        o.children.pop();
    });
    assert!(!text.window().onscreen);
}

#[test]
fn a_browser_warms_up_until_a_word_has_a_size() {
    let text = open(app("Google Chrome", "Chromium"));
    text.host().change("app/text", |o| o.unsized_letters = true);
    assert_eq!(text.bounds(4..7), Ok(Rect::new(0.0, 0.0, 0.0, 0.0)));
    assert!(text.warming());
    text.host()
        .change("app/text", |o| o.unsized_letters = false);
    assert_eq!(text.bounds(4..7), Ok(dia()));
    assert!(!text.warming());
}

#[test]
fn an_app_that_is_no_browser_does_not_warm_up() {
    assert!(!open(app("gedit", "gtk")).warming());
}

#[test]
fn a_page_described_late_is_found_while_it_warms_up() {
    let fake = app("Google Chrome", "Chromium");
    fake.app("app").asleep.set(true);
    let text = AppText::find(fake, None, TEXT).unwrap();
    assert!(text.warming());
    // It is not off the screen: nothing is known of it.
    assert!(text.window().onscreen);
    assert_eq!(text.bounds(4..7), Err(SurfaceError::Failed));
    text.bounds_context();
    assert_eq!(text.bounds(4..7), Ok(dia()));
}

#[test]
fn an_app_too_slow_for_the_first_look_is_found_by_the_next() {
    let fake = app("gedit", "gtk");
    fake.call_takes.set(Duration::from_millis(35));
    let text = AppText::find(fake, None, TEXT).unwrap();
    assert!(text.warming());
    text.bounds_context();
    assert_eq!(text.bounds(4..7), Ok(dia()));
    assert!(!text.warming());
}

#[test]
fn a_page_that_never_comes_stops_warming_up() {
    let fake = app("Google Chrome", "Chromium");
    fake.change("app/text", |o| o.selection = None);
    let text = AppText::find(fake, None, TEXT).unwrap();
    text.host().wait(Duration::from_secs(9));
    assert!(text.warming());
    text.host().wait(Duration::from_secs(1));
    assert!(!text.warming());
}

#[test]
fn an_app_that_hangs_is_left_alone_for_a_while() {
    let text = open(browser());
    let hang = |silence| {
        text.host()
            .silent
            .borrow_mut()
            .insert(node("app/text"), silence);
    };
    hang(Silence::TimedOut);
    assert_eq!(text.bounds(4..7), Err(SurfaceError::Failed));
    let asked = text.host().calls.borrow().len();
    assert_eq!(text.string(4..7), Err(SurfaceError::Failed));
    assert_eq!(text.host().calls.borrow().len(), asked);
    text.host().silent.borrow_mut().clear();
    text.host().wait(Duration::from_secs(1));
    assert_eq!(text.bounds(4..7), Ok(dia()));
    // One that closed is gone for good, and not slow.
    hang(Silence::Gone);
    assert_eq!(text.bounds(4..7), Err(SurfaceError::Gone));
}
