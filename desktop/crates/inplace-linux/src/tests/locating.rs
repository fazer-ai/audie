use std::time::Duration;

use audie_inplace::gnome::{Toolkit, Windowing};
use audie_inplace::space::Rect;

use super::fake::{Fake, Object, WINDOW, node};
use crate::host::Silence;
use crate::locate::{Anchor, FIRST_LOOK, Lookup, locate};

const TEXT: &str = "um texto";

fn look(fake: &Fake) -> Lookup {
    locate(fake, None, Windowing::Wayland, TEXT, FIRST_LOOK)
}

fn found(fake: &Fake) -> Box<Anchor> {
    match look(fake) {
        Lookup::Found(anchor) => anchor,
        other => panic!("{other:?}"),
    }
}

fn editor(name: &str, toolkit: &str) -> Fake {
    let fake = Fake::with_app(name, toolkit);
    fake.change("app/frame", |o| o.children = vec![node("app/text")]);
    fake.put("app/text", &[], Object::selected(TEXT).focused());
    fake
}

#[test]
fn the_text_is_found_in_the_active_window() {
    let anchor = found(&editor("gedit", "gtk"));
    assert_eq!(anchor.toolkit, Toolkit::Gtk);
    assert_eq!(anchor.frame, node("app/frame"));
    assert_eq!(anchor.window, node(WINDOW));
}

#[test]
fn gtk_4_is_walked_through_to_the_focus() {
    let mut fake = editor("gnome-text-editor", "GTK");
    fake.apps[1].1.gtk4 = true;
    fake.change("app/frame", |o| {
        o.children = vec![node("app/hidden"), node("app/box")];
    });
    let mut hidden = Object::default();
    hidden.states.showing = false;
    fake.put("app/hidden", &["app/hidden/label"], hidden);
    fake.put("app/hidden/label", &[], Object::selected("x").focused());
    fake.put("app/box", &["app/text"], Object::default());
    assert_eq!(found(&fake).letters.nodes(), [node("app/text")]);
}

#[test]
fn the_selection_may_be_around_the_focus() {
    let fake = editor("Firefox", "Gecko");
    fake.change("app/frame", |o| o.children = vec![node("app/page")]);
    fake.put("app/page", &["app/link"], Object::selected(TEXT));
    fake.put("app/link", &[], Object::text("link").focused());
    assert_eq!(found(&fake).letters.nodes(), [node("app/page")]);
}

#[test]
fn another_text_an_unknown_app_and_no_window_are_not_here() {
    let other = editor("gedit", "gtk");
    other.change("app/text", |o| *o = Object::selected("outro").focused());
    let qt = editor("kate", "Qt");
    let none = editor("gedit", "gtk");
    none.move_window(WINDOW, Rect::new(100.0, 50.0, 300.0, 200.0));
    for fake in [other, qt, none] {
        assert!(matches!(look(&fake), Lookup::NotHere));
    }
}

#[test]
fn chromium_is_woken_and_looked_at_again() {
    let fake = editor("Google Chrome", "Chromium");
    fake.app("app").asleep.set(true);
    assert!(matches!(look(&fake), Lookup::NotYet));
    assert!(!fake.app("app").asleep.get());
    found(&fake);
}

#[test]
fn an_app_too_busy_to_answer_is_looked_at_again() {
    let fake = editor("gedit", "gtk");
    fake.silent
        .borrow_mut()
        .insert(node("app/text"), Silence::TimedOut);
    assert!(matches!(look(&fake), Lookup::NotYet));
    fake.silent.borrow_mut().clear();
    // Even when it does not say its name.
    fake.silent
        .borrow_mut()
        .insert(node("app"), Silence::TimedOut);
    assert!(matches!(look(&fake), Lookup::NotYet));
    fake.silent.borrow_mut().clear();
    // So is one that answers, but too slowly for all there is to ask.
    fake.call_takes.set(Duration::from_millis(150));
    assert!(matches!(look(&fake), Lookup::NotYet));
}

#[test]
fn of_two_windows_the_active_one_is_looked_at_and_then_the_one_asked_for() {
    let fake = editor("gedit", "gtk").add_app("other", "gedit", "gtk", 77);
    fake.put("other", &["other/frame"], Object::default());
    let active_elsewhere =
        |fake: &Fake| match locate(fake, Some(77), Windowing::Wayland, TEXT, FIRST_LOOK) {
            Lookup::Found(anchor) => anchor.frame.path,
            other => panic!("{other:?}"),
        };
    fake.put("other/frame", &["other/text"], Object::default());
    fake.put("other/text", &[], Object::selected(TEXT).focused());
    assert_eq!(active_elsewhere(&fake), "app/frame");
    fake.change("app/text", |o| o.selection = None);
    assert_eq!(active_elsewhere(&fake), "other/frame");
    // Not asked for and not active, it is no place to look.
    assert!(matches!(look(&fake), Lookup::NotHere));
}

#[test]
fn the_highest_of_two_windows_of_the_same_size_is_the_one_in_use() {
    let fake = editor("gedit", "gtk");
    fake.change("shell/group", |o| {
        o.children.insert(1, node("shell/twin"));
    });
    fake.move_window("shell/twin", Rect::new(300.0, 150.0, 800.0, 600.0));
    assert_eq!(found(&fake).window, node(WINDOW));
}

#[test]
fn a_text_selected_in_this_app_is_not_marked() {
    let mut fake = editor("audie", "gtk");
    fake.apps[1].1.process = std::process::id();
    assert!(matches!(look(&fake), Lookup::NotHere));
}
