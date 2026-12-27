use std::sync::Arc;
use std::time::Duration;

use audie_inplace::space::{AxPoints, Rect};
use audie_inplace::{SurfaceError, TextSurface, Upkeep};

use super::fake::{Fake, Node, face};
use crate::host::Patience;
use crate::locate::locate;
use crate::modes::{ModeUpkeep, Modes};

const TEXT: &str = "O leitor destaca a palavra que esta sendo lida";

struct Reading {
    fake: Fake,
    modes: Arc<Modes<Fake>>,
    page: Box<dyn TextSurface<AxPoints>>,
}

fn read(fake: Fake, text: &str) -> Reading {
    let modes = Arc::new(Modes::new(fake.clone()));
    let page = locate(&fake, &modes, Some(42), text).unwrap();
    Reading { fake, modes, page }
}

fn whole(text: &str) -> Reading {
    let length = u32::try_from(text.len()).unwrap();
    read(Fake::page(text, 0..length), text)
}

#[test]
fn a_word_is_placed_by_walking_the_words_of_the_page() {
    let Reading { fake, page, .. } = read(Fake::page(TEXT, 2..46), &TEXT[2..]);
    // "palavra", from the start of the selection.
    assert_eq!(page.string(17..24).unwrap(), "palavra");
    assert_eq!(page.bounds(17..24), Ok(Rect::new(190.0, 0.0, 70.0, 18.0)));
    assert_eq!(fake.world().nodes[1].patience, Some(Patience::Tick));
}

#[test]
fn an_editable_container_is_walked_by_its_pieces_of_text() {
    let leaf = |at: usize, text: &str| Node {
        role: "AXStaticText",
        parent: Some(1),
        text: text.into(),
        at: u32::try_from(at).unwrap(),
        ..Node::default()
    };
    let words = "um dois tres quatro";
    let fake = |leaves: Vec<Node>| {
        let mut nodes = vec![
            Node::default(),
            Node {
                role: "AXWebArea",
                parent: Some(0),
                text: format!("*{words}"),
                selected: Some(0..20),
                ..Node::default()
            },
        ];
        nodes.extend(leaves);
        let fake = Fake::new(nodes);
        let mut world = fake.world();
        world.focused = Some(1);
        world.family = Some(audie_inplace::chromium::Family::Electron);
        world.stuck = true;
        drop(world);
        fake
    };
    let leaves = || vec![leaf(1, "um dois "), leaf(9, "tres quatro")];
    let text = format!("*{words}");
    let found = read(fake(leaves()), &text);
    assert_eq!(
        found.page.bounds(9..13),
        Ok(Rect::new(90.0, 0.0, 40.0, 18.0))
    );

    // A container that takes too long is walked as far as it went.
    let slow = read(fake(leaves()), &text);
    slow.fake.world().answer_takes = Duration::from_millis(200);
    assert_eq!(slow.page.bounds(9..13), Err(SurfaceError::Failed));
}

#[test]
fn a_page_with_no_rectangles_is_warming_up_for_a_while() {
    let Reading { fake, page, .. } = whole(TEXT);
    fake.world().no_rectangles = true;
    assert!(page.bounds(0..1).unwrap().is_empty());
    assert!(page.warming());
    fake.world().no_rectangles = false;
    assert!(page.bounds(0..1).is_ok());
    fake.pass(Duration::from_secs(10));
    assert!(!page.warming());
}

#[test]
fn rectangles_that_go_away_with_the_mode_end_the_highlight() {
    let reading = whole(TEXT);
    assert!(reading.page.bounds(0..1).is_ok());
    // A window manager turned it off around a resize.
    let mut world = reading.fake.world();
    world.mode = Some(false);
    world.no_rectangles = true;
    drop(world);
    assert_eq!(reading.page.bounds(2..8), Err(SurfaceError::Gone));
    // It is no longer ours: whoever has it on now keeps it.
    reading.fake.world().mode = Some(true);
    ModeUpkeep(reading.modes).stop();
    assert_eq!(reading.fake.world().told, [true]);
}

#[test]
fn a_refusal_ends_the_highlight_only_when_the_mode_is_off() {
    let Reading { fake, page, .. } = whole(TEXT);
    fake.world().refuses = true;
    // Before any rectangle the mode is still being applied.
    fake.world().mode = Some(false);
    assert_eq!(page.bounds(0..1), Err(SurfaceError::Failed));
    fake.world().refuses = false;
    fake.world().mode = Some(true);
    assert!(page.bounds(0..1).is_ok());
    fake.world().refuses = true;
    assert_eq!(page.bounds(0..1), Err(SurfaceError::Failed));
    fake.world().mode = Some(false);
    assert_eq!(page.bounds(0..1), Err(SurfaceError::Gone));
}

#[test]
fn the_font_of_a_page_is_found_from_the_words_around() {
    let Reading { fake, page, .. } = whole(TEXT);
    fake.world().installed = vec![face("Wide", 0.0), face("Georgia", 0.0)];
    let font = page.font(2..8).unwrap();
    assert_eq!(font.name, "Georgia");
    assert_eq!(font.size, 16.0);
    assert_eq!(font.baseline, Some(4.0));
}

#[test]
fn a_page_that_names_its_font_is_not_guessed_at() {
    let Reading { fake, page, .. } = whole(TEXT);
    fake.world().font.name = Some("Menlo-Regular".into());
    let before = fake.world().questions;
    assert_eq!(page.font(0..1).unwrap().name, "Menlo-Regular");
    assert!(fake.world().questions - before < 10);
}

#[test]
fn a_slow_page_is_sampled_for_a_short_time() {
    let text = "palavra ".repeat(60);
    let text = text.trim_end();
    let Reading { fake, page, .. } = whole(text);
    fake.world().installed = vec![face("Georgia", 0.0)];
    // Walked to the end first, so that only the sampling is measured.
    let last = u32::try_from(text.len()).unwrap();
    assert!(page.bounds(last - 7..last).is_ok());
    fake.world().answer_takes = Duration::from_millis(20);
    let before = fake.world().now;
    assert!(page.font(0..7).is_some());
    let took = fake.world().now - before;
    assert!(took < Duration::from_millis(400), "{took:?}");
}

#[test]
fn a_word_in_a_style_no_other_word_has_is_its_own_sample() {
    // Split at spaces, no word of the selection starts where the italic does.
    let Reading { fake, page, .. } = whole("um dois-tres quatro");
    fake.world().installed = vec![face("Georgia", 0.0)];
    fake.world().italic = 8..12;
    assert!(page.font(0..2).is_some());
    assert_eq!(page.font(8..12).unwrap().name, "Georgia");
}
