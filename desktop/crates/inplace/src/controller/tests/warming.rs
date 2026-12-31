//! A surface that does not give rectangles yet.

use super::*;
use crate::controller::segment::WARMUP_RETRY;

/// A grid that gives empty rectangles, as a Chromium page does until it turns
/// on its complete accessibility mode, warming up or not.
fn chromium_grid(warming: bool) -> Grid {
    let grid = Grid::new();
    grid.set(|g| {
        g.empty_rects = true;
        g.warming = warming;
    });
    grid
}

#[test]
fn a_warming_surface_shows_the_text_until_its_first_word_is_placed() {
    let mut s = Setup::over(chromium_grid(true));
    assert_eq!(s.active(), [false]);
    assert_eq!(s.at(50, ms(30)), None);
    assert_eq!(s.active(), [false]);

    // The mode applies: the next retry finds the word being read.
    s.grid.set(|g| g.empty_rects = false);
    let drawing = s.at(150, ms(30) + WARMUP_RETRY);
    assert_eq!(word(drawing).0, Rect::new(130.0, 100.0, 40.0, 16.0));
    assert_eq!(s.active(), [false, true]);
}

#[test]
fn a_warming_surface_is_asked_again_only_now_and_then() {
    let mut s = Setup::over(chromium_grid(true));
    s.at(50, ms(10));
    s.grid.set(|g| g.empty_rects = false);
    // Too soon after the last retry: still the overlay.
    s.at(50, ms(40));
    assert_eq!(s.active(), [false]);
    s.at(50, ms(10) + WARMUP_RETRY);
    assert_eq!(s.active(), [false, true]);
}

#[test]
fn a_surface_that_is_not_warming_up_is_never_asked_again() {
    let mut s = Setup::over(chromium_grid(false));
    s.grid.set(|g| g.empty_rects = false);
    assert_eq!(s.at(50, ms(1000)), None);
    assert_eq!(s.active(), [false]);
}

#[test]
fn a_surface_that_stops_warming_without_rectangles_stays_in_the_overlay() {
    let mut s = Setup::over(chromium_grid(true));
    s.at(50, ms(10));
    s.grid.set(|g| {
        g.warming = false;
        g.empty_rects = false;
    });
    assert_eq!(s.at(150, ms(1000)), None);
    assert_eq!(s.active(), [false]);
}

#[test]
fn a_warming_surface_that_misses_the_text_check_is_asked_again() {
    let mut s = Setup::over(chromium_grid(true));
    s.at(50, ms(10));
    // Rectangles arrive, but the text query times out while the page rebuilds.
    s.grid.set(|g| {
        g.empty_rects = false;
        g.string_fails = true;
    });
    s.at(50, ms(10) + WARMUP_RETRY);
    assert_eq!(s.active(), [false]);
    s.grid.set(|g| g.string_fails = false);
    s.at(50, ms(10) + WARMUP_RETRY * 2);
    assert_eq!(s.active(), [false, true]);
}

#[test]
fn a_warming_surface_whose_text_changed_falls_back_for_good() {
    let mut s = Setup::over(chromium_grid(true));
    s.at(50, ms(10));
    s.grid.set(|g| {
        g.empty_rects = false;
        g.replaced = Some(TEXT.replace("Um", "Xy"));
    });
    assert_eq!(s.at(50, ms(1000)), None);
    assert_eq!(s.at(50, ms(2000)), None);
    assert_eq!(s.active(), [false]);
}

#[test]
fn a_surface_that_warms_up_before_the_first_sound_is_drawn_over_from_the_start() {
    // A voice that is loaded for the first time takes longer than the surface.
    let mut s = Setup::over(chromium_grid(true));
    s.c.tick(s.t0 + ms(30));
    s.grid.set(|g| g.empty_rects = false);
    s.c.tick(s.t0 + ms(30) + WARMUP_RETRY);
    assert_eq!(s.active(), [false, true]);
    assert!(s.c.platform.shown.iter().all(Option::is_none));

    s.grid.set(|g| g.warming = false);
    let drawing = s.at(150, ms(5000));
    assert_eq!(word(drawing).0, Rect::new(130.0, 100.0, 40.0, 16.0));
    assert_eq!(s.active(), [false, true]);
}

#[test]
fn a_surface_is_asked_only_now_and_then_before_the_first_sound() {
    let mut s = Setup::over(chromium_grid(true));
    let asked = |s: &Setup| s.grid.state.lock().unwrap().bounds_asked;
    let before = asked(&s);
    for tick in 1..=10 {
        s.c.tick(s.t0 + ms(10 * tick));
    }
    assert_eq!(asked(&s), before + 1);
    assert_eq!(s.active(), [false]);
}
