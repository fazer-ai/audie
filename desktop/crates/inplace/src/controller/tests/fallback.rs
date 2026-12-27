//! When the overlay shows the text instead.

use super::*;

#[test]
fn a_copied_selection_stays_in_the_overlay() {
    let recorder = Recorder {
        read: Read::Copy,
        ..Recorder::new()
    };
    let mut s = Setup::with(recorder, true, None);
    assert_eq!(s.active(), [false]);
    s.at(150, Duration::ZERO);
    assert!(s.c.platform.shown.iter().all(Option::is_none));
}

#[test]
fn the_setting_off_never_opens_the_app() {
    let recorder = Recorder {
        look: Look {
            enabled: false,
            ..LOOK
        },
        ..Recorder::new()
    };
    let s = Setup::with(recorder, true, None);
    assert_eq!(s.active(), [false]);
    assert_eq!(s.c.platform.opened, 0);
}

#[test]
fn an_implausible_first_word_falls_back_at_once() {
    let grid = Grid::new();
    // The words land far from the element.
    grid.set(|g| g.offset_y = 5000.0);
    let s = Setup::over(grid);
    assert_eq!(s.active(), [false]);
}

#[test]
fn the_app_text_changing_under_a_word_falls_back() {
    let mut s = Setup::new();
    word(s.at(50, Duration::ZERO));
    s.grid
        .set(|g| g.replaced = Some("Um XXXX tres quatro cinco seis sete. Oito nove.".into()));
    assert_eq!(s.at(150, ms(30)), None);
    assert_eq!(s.active(), [true, false]);
    // For good: the same word is not drawn at the next tick.
    assert_eq!(s.at(150, ms(60)), None);
    assert_eq!(s.active(), [true, false]);
}

#[test]
fn the_element_gone_falls_back() {
    let mut s = Setup::new();
    s.at(50, Duration::ZERO);
    s.grid.set(|g| g.gone = true);
    assert_eq!(s.at(60, ms(30)), None);
    assert_eq!(s.active(), [true, false]);
}

#[test]
fn rectangles_lost_mid_reading_give_the_text_back_for_the_rest_of_it() {
    // A Chromium page whose mode another app turned off: its surface answers
    // that the text is gone, and the highlight does not come back even when the
    // page answers again.
    let mut s = Setup::new();
    word(s.at(50, ms(10)));
    s.grid.set(|g| g.gone = true);
    s.at(150, ms(100));
    assert_eq!(s.active(), [true, false]);
    s.grid.set(|g| g.gone = false);
    assert_eq!(s.at(250, ms(2000)), None);
    assert_eq!(s.active(), [true, false]);
}

#[test]
fn the_end_of_the_read_hides_the_panel() {
    let mut s = Setup::new();
    s.at(150, Duration::ZERO);
    s.c.on_ended(&ended());
    assert_eq!(s.c.platform.shown.last(), Some(&None));
    assert!(!s.c.following());
}

#[test]
fn the_end_of_another_read_changes_nothing() {
    let mut s = Setup::new();
    s.at(150, Duration::ZERO);
    s.c.on_ended(&ReadingEnded {
        read_id: 6,
        ..ended()
    });
    assert!(s.c.following());
    assert!(s.at(150, ms(30)).is_some());
}
