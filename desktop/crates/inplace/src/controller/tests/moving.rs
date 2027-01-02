//! Scrolls, window moves and what hides the source window.

use super::*;

#[test]
fn a_scroll_hides_the_highlight_until_it_settles() {
    let mut s = Setup::new();
    word(s.at(150, Duration::ZERO));
    // Same word, its rectangle moved: scrolled.
    s.grid.set(|g| g.offset_y = -10.0);
    assert_eq!(s.at(150, ms(30)), None);
    // Still within the settle time.
    let shown = s.c.platform.shown.len();
    s.at(150, ms(100));
    assert_eq!(s.c.platform.shown.len(), shown);
    // Settled: drawn at the new place.
    assert_eq!(word(s.at(150, ms(200))).0.y, 110.0);
    // The overlay was never told to show the text.
    assert_eq!(s.active(), [true]);
}

#[test]
fn a_window_move_hides_the_highlight_until_it_settles() {
    let mut s = Setup::new();
    s.at(150, Duration::ZERO);
    s.grid
        .set(|g| g.window = Some(Rect::new(95.0, 60.0, 400.0, 500.0)));
    assert_eq!(s.at(150, ms(30)), None);
    word(s.at(150, ms(200)));
}

#[test]
fn a_window_on_another_workspace_hides_then_gives_the_text_back() {
    let mut s = Setup::new();
    s.at(150, Duration::ZERO);
    s.grid.set(|g| g.offscreen = true);
    assert_eq!(s.at(150, ms(30)), None);
    assert_eq!(s.active(), [true]);
    s.at(150, ms(1100));
    assert_eq!(s.active(), [true, false]);
    // Back on screen: drawn again, and the overlay hides the text.
    s.grid.set(|g| g.offscreen = false);
    word(s.at(150, ms(1200)));
    assert_eq!(s.active(), [true, false, true]);
}

/// The voice stops between words all the time, which says nothing of what is under the next one.
#[test]
fn a_pause_between_words_does_not_take_back_the_text_of_a_covered_word() {
    let mut s = Setup::new();
    s.at(150, Duration::ZERO);
    s.grid
        .set(|g| g.occluders = vec![Rect::new(0.0, 0.0, 1000.0, 1000.0)]);
    s.at(150, ms(30));
    s.at(500, ms(500));
    s.at(150, ms(1040));
    assert_eq!(s.active(), [true, false]);
    s.at(500, ms(1100));
    assert_eq!(s.active(), [true, false]);
    s.grid.set(|g| g.occluders.clear());
    assert!(s.at(150, ms(1200)).is_some());
    assert_eq!(s.active(), [true, false, true]);
}

#[test]
fn a_window_hidden_twice_for_a_moment_does_not_give_the_text_back() {
    let mut s = Setup::new();
    s.grid.set(|g| g.offscreen = true);
    s.at(150, Duration::ZERO);
    s.grid.set(|g| g.offscreen = false);
    word(s.at(150, ms(500)));
    s.grid.set(|g| g.offscreen = true);
    s.at(150, ms(1200));
    assert_eq!(s.active(), [true]);
}

#[test]
fn a_word_under_another_window_is_not_drawn_over_it() {
    let mut s = Setup::new();
    word(s.at(150, Duration::ZERO));
    // A window over "dois", at 130 to 170, and not over "Um", at 100 to 120.
    s.grid
        .set(|g| g.occluders = vec![Rect::new(140.0, 0.0, 500.0, 500.0)]);
    assert_eq!(s.at(150, ms(30)), None);
    word(s.at(50, ms(60)));
    assert_eq!(s.active(), [true]);
    // Covered for long, the text goes back to the overlay until it shows.
    s.at(150, ms(100));
    s.at(150, ms(1100));
    assert_eq!(s.active(), [true, false]);
    s.grid.set(|g| g.occluders.clear());
    word(s.at(150, ms(1130)));
    assert_eq!(s.active(), [true, false, true]);
}

#[test]
fn a_sentence_with_a_line_under_another_window_is_not_drawn() {
    let mut s = Setup::with(Recorder::new(), false, None);
    lines(s.at(150, Duration::ZERO));
    // Only the second line, "sete.", at y 120.
    s.grid
        .set(|g| g.occluders = vec![Rect::new(100.0, 118.0, 20.0, 20.0)]);
    assert_eq!(s.at(150, ms(30)), None);
    s.grid.set(|g| g.occluders.clear());
    assert_eq!(lines(s.at(150, ms(60))).len(), 2);
}
