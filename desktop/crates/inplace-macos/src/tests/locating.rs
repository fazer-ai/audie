use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use audie_inplace::chromium::Family;
use audie_inplace::space::{AxPoints, Rect};
use audie_inplace::{TextSurface, WindowRef};
use audie_timeline::Utf16Index;

use super::fake::{APP, Fake, Node, WINDOW};
use crate::host::Patience;
use crate::locate::locate;
use crate::modes::Modes;

type Found = Option<Box<dyn TextSurface<AxPoints>>>;

const TEXT: &str = "antes Um dois tres depois";
const SELECTED: Range<u32> = 6..18;

fn find(fake: &Fake, process: Option<u32>) -> Found {
    let modes = Arc::new(Modes::new(fake.clone()));
    locate(fake, &modes, process, "Um dois tres")
}

#[test]
fn a_text_view_is_found_by_the_index_of_its_selection() {
    let fake = Fake::editor(TEXT, SELECTED);
    let found = find(&fake, Some(42)).unwrap();
    assert_eq!(found.string(3..7).unwrap(), "dois");
    assert_eq!(found.bounds(3..7), Ok(Rect::new(90.0, 0.0, 40.0, 18.0)));
    assert_eq!(found.window_ref(), WindowRef::new(WINDOW));
    // Patient while it was looked for, not while it is read.
    assert_eq!(fake.world().nodes[1].patience, Some(Patience::Tick));
}

#[test]
fn the_font_the_app_names_is_the_font_of_the_word() {
    let fake = Fake::editor(TEXT, SELECTED);
    let found = find(&fake, None).unwrap();
    assert_eq!(found.font(3..7), None);
    fake.world().font.name = Some("Georgia".into());
    let font = found.font(3..7).unwrap();
    assert_eq!((font.name.as_str(), font.size), ("Georgia", 16.0));
}

/// Safari: a link has the focus, and the selection is on the page above it, only as markers.
#[test]
fn the_selection_of_a_page_is_found_above_the_focus() {
    let fake = Fake::new(vec![
        Node {
            role: "AXWebArea",
            text: TEXT.into(),
            selected: Some(SELECTED),
            ..Node::default()
        },
        Node {
            role: "AXLink",
            parent: Some(0),
            ..Node::default()
        },
    ]);
    let found = find(&fake, Some(42)).unwrap();
    assert_eq!(found.string(0..2).unwrap(), "Um");
    assert_eq!(found.bounds(0..2), Ok(Rect::new(60.0, 0.0, 20.0, 18.0)));
}

/// Safari and audie's own window: the selection goes over a button with an icon, or ends at it.
#[test]
fn an_icon_in_the_selection_does_not_move_the_words() {
    for text in ["Um dois\n\u{fffc}tres", "Um dois tres\n\u{fffc}"] {
        let page = format!("antes {text} depois");
        let end = 6 + u32::try_from(text.chars().count()).unwrap();
        let fake = Fake::new(vec![Node {
            role: "AXWebArea",
            text: page,
            selected: Some(6..end),
            ..Node::default()
        }]);
        let modes = Arc::new(Modes::new(fake.clone()));
        // As accessibility gives it, and as a copy does.
        for read in [text.to_owned(), text.replace('\u{fffc}', "")] {
            let found = locate(&fake, &modes, Some(42), &read).unwrap();
            assert_eq!(found.string(3..7).unwrap(), "dois");
            let tres = Utf16Index::new(&read).to_u16(read.find("tres").unwrap());
            assert_eq!(found.string(tres..tres + 4).unwrap(), "tres");
        }
    }
}

/// A page asked for the first time knows the text before it knows where the words are.
#[test]
fn a_text_just_found_is_given_time_to_know_where_its_words_are() {
    let fake = Fake::editor(TEXT, SELECTED);
    let found = find(&fake, Some(42)).unwrap();
    assert!(found.warming());
    fake.pass(Duration::from_secs(4));
    assert!(!found.warming());
}

#[test]
fn another_selection_is_not_the_text() {
    assert!(find(&Fake::editor(TEXT, 0..5), Some(42)).is_none());
    assert!(find(&Fake::page(TEXT, 0..12), Some(42)).is_none());
}

#[test]
fn the_app_the_text_came_from_is_asked_when_the_focus_is_elsewhere() {
    let fake = Fake::editor(TEXT, SELECTED);
    let mut world = fake.world();
    world.nodes.push(Node {
        process: 99,
        ..Node::default()
    });
    world.focused = Some(2);
    drop(world);
    assert!(find(&fake, Some(42)).is_none());
    fake.world().focused_in = vec![(APP, 1)];
    assert!(find(&fake, Some(42)).is_some());
}

#[test]
fn with_no_process_the_app_in_front_is_asked() {
    let fake = Fake::editor(TEXT, SELECTED);
    let mut world = fake.world();
    world.focused = None;
    world.focused_in = vec![(APP, 1)];
    drop(world);
    assert!(find(&fake, None).is_none());
    fake.world().front = Some(APP);
    assert!(find(&fake, None).is_some());
}

#[test]
fn an_app_that_answers_late_is_not_asked_up_the_tree() {
    let nested = || {
        let up = |parent| Node {
            parent,
            ..Node::default()
        };
        let mut page = up(None);
        page.text = TEXT.into();
        page.selected = Some(SELECTED);
        Fake::new(vec![page, up(Some(0)), up(Some(1))])
    };
    assert!(find(&nested(), Some(42)).is_some());
    let slow = nested();
    slow.world().answer_takes = Duration::from_millis(250);
    assert!(find(&slow, Some(42)).is_none());
    let asked = slow.world().questions;
    assert!(asked <= 4, "{asked} questions");
}

#[test]
fn only_a_page_of_a_chromium_app_gets_its_mode_turned_on() {
    let page = Fake::page(TEXT, SELECTED);
    assert!(find(&page, Some(42)).is_some());
    assert_eq!(page.world().told, [true]);

    let field = Fake::editor(TEXT, SELECTED);
    field.world().family = Some(Family::Electron);
    assert!(find(&field, Some(42)).is_some());
    assert!(field.world().told.is_empty());
}

#[test]
fn a_chromium_app_that_shows_no_page_yet_is_asked_for_it() {
    // No element in focus, and then a window with nothing in it.
    for focused in [None, Some(0)] {
        let fake = Fake::page(TEXT, SELECTED);
        fake.world().focused = focused;
        let modes = Arc::new(Modes::new(fake.clone()));
        let look = || locate(&fake, &modes, Some(42), "Um dois tres");
        assert!(look().is_none());
        assert!(look().is_none());
        assert_eq!(fake.world().told, [true]);
        fake.world().focused = Some(1);
        assert!(look().is_some());
        assert_eq!(fake.world().told, [true]);
    }
}
