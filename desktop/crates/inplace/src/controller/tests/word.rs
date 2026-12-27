//! The word on screen: where it is drawn, and when its text is drawn again.

use super::*;
use crate::controller::word::RECHECK;

#[test]
fn a_word_is_drawn_over_its_place_alone() {
    let mut s = Setup::new();
    assert_eq!(s.active(), [true]);
    s.grid.set(|g| g.bounds_asked = 0);
    let drawing = s.at(150, Duration::ZERO);
    // The word is the one highlight: the sentence is not measured.
    assert_eq!(s.grid.state.lock().unwrap().bounds_asked, 1);
    assert_eq!(
        drawing.as_ref().unwrap().window,
        WindowRef::new("the source window")
    );
    let (rect, mark, text) = word(drawing);
    // "dois" at units 3..7 of the first line.
    assert_eq!(rect, Rect::new(130.0, 100.0, 40.0, 16.0));
    assert!(matches!(mark, WordMark::Fill { .. }));
    // With the app's text and font, for the strong marker.
    let text = text.unwrap();
    assert_eq!(text.text.expose(), "dois");
    assert_eq!(text.font.name, "Menlo-Regular");
}

#[test]
fn the_scale_of_the_display_goes_with_the_drawing() {
    let mut s = Setup::new();
    s.grid.set(|g| g.scale = Scale::new(1.5));
    let drawing = s.at(150, Duration::ZERO).unwrap();
    assert_eq!(drawing.scale, Scale::new(1.5));
}

#[test]
fn a_pause_between_words_draws_nothing_and_keeps_the_read_in_place() {
    let mut s = Setup::new();
    let drawing = s.at(500, Duration::ZERO).unwrap();
    assert_eq!(drawing.highlight, Highlight::Gap);
    s.at(500, ms(5000));
    assert_eq!(s.active(), [true]);
}

#[test]
fn a_word_with_no_font_from_the_app_keeps_the_translucent_marker() {
    let mut s = Setup::new();
    s.grid.set(|g| g.no_font = true);
    assert!(word(s.at(150, Duration::ZERO)).2.is_none());
}

#[test]
fn the_word_text_follows_the_word_and_is_asked_once_per_word() {
    let mut s = Setup::new();
    assert_eq!(text(s.at(50, Duration::ZERO)).as_deref(), Some("Um"));
    // The font goes away mid word: the word keeps the text it had.
    s.grid.set(|g| g.no_font = true);
    assert_eq!(text(s.at(60, ms(30))).as_deref(), Some("Um"));
    // The next word asks again.
    assert_eq!(text(s.at(150, ms(60))), None);
}

#[test]
fn an_edit_under_a_paused_word_is_caught_by_the_recheck() {
    let mut s = Setup::new();
    assert!(text(s.at(50, Duration::ZERO)).is_some());
    // Paused on "Um", the user types over it with a word as wide.
    s.grid
        .set(|g| g.replaced = Some(TEXT.replacen("Um", "Xy", 1)));
    // Before the recheck the redrawn word stays.
    assert!(s.at(50, ms(100)).is_some());
    // After it, the text goes back to the overlay.
    assert_eq!(s.at(50, RECHECK + ms(10)), None);
    assert_eq!(s.active(), [true, false]);
}

#[test]
fn a_recheck_with_no_answer_stops_the_redraw() {
    let mut s = Setup::new();
    assert!(text(s.at(50, Duration::ZERO)).is_some());
    // Paused, the app stops answering for its text but not its bounds: the word
    // may have changed, so it is not redrawn.
    s.grid.set(|g| g.string_fails = true);
    assert_eq!(text(s.at(50, RECHECK + ms(10))), None);
    // The app answers again: the next recheck brings the redraw back, and still
    // catches an edit after that.
    s.grid.set(|g| g.string_fails = false);
    assert!(text(s.at(50, RECHECK * 2 + ms(20))).is_some());
    s.grid
        .set(|g| g.replaced = Some(TEXT.replacen("Um", "Xy", 1)));
    assert_eq!(s.at(50, RECHECK * 3 + ms(30)), None);
}

#[test]
fn a_new_font_on_a_paused_word_shows_at_the_recheck() {
    let mut s = Setup::new();
    assert!(text(s.at(50, Duration::ZERO)).is_some());
    // Paused, the user sets the word in a font the app cannot name.
    s.grid.set(|g| g.no_font = true);
    assert_eq!(text(s.at(50, RECHECK + ms(10))), None);
}

#[test]
fn an_underline_asks_for_no_font() {
    let recorder = Recorder {
        look: Look {
            style: HighlightStyle::Underline,
            color: HighlightColor::Yellow,
            ..LOOK
        },
        ..Recorder::new()
    };
    let mut s = Setup::with(recorder, true, None);
    let (_, mark, text) = word(s.at(150, Duration::ZERO));
    assert!(matches!(mark, WordMark::Bar { .. }));
    assert!(text.is_none());
}

#[test]
fn a_word_half_scrolled_out_keeps_the_translucent_marker() {
    let mut s = Setup::new();
    assert!(text(s.at(50, Duration::ZERO)).is_some());
    // "Um" scrolls 5 up, past the top of the visible area.
    s.grid.set(|g| g.offset_y = 5.0);
    s.at(60, ms(30));
    let (rect, _, text) = word(s.at(70, ms(400)));
    // Cut at the visible area, with 2 of slack above it.
    assert_eq!(rect.h, 13.0);
    assert!(text.is_none());
}

#[test]
fn word_highlight_off_draws_only_the_sentence_split_per_line() {
    let mut s = Setup::with(Recorder::new(), false, None);
    let sentence = lines(s.at(150, Duration::ZERO));
    // The sentence crosses the line break: two rectangles, not one.
    assert_eq!(sentence.len(), 2);
    assert_eq!(sentence[0].y, 100.0);
    assert_eq!(sentence[1].y, 120.0);
}

#[test]
fn the_sentence_is_measured_once_while_nothing_moves() {
    let mut s = Setup::with(Recorder::new(), false, None);
    let first = s.at(150, Duration::ZERO);
    s.grid.set(|g| g.bounds_asked = 0);
    assert_eq!(s.at(160, ms(30)), first);
    assert_eq!(s.grid.state.lock().unwrap().bounds_asked, 0);
}

#[test]
fn a_rewritten_chunk_lights_only_its_sentence() {
    let mut s = Setup::with(Recorder::new(), true, Some(FallbackReason::LlmRewrite));
    assert_eq!(lines(s.at(150, Duration::ZERO)).len(), 2);
    assert_eq!(s.active(), [true]);
}

#[test]
fn an_older_revision_of_a_chunk_does_not_replace_a_newer_one() {
    let mut s = Setup::new();
    s.c.on_chunk(ChunkTimeline {
        revision: 2,
        words: vec![span("seis", 0, 1000)],
        ..chunk(None)
    });
    s.c.on_chunk(ChunkTimeline {
        revision: 1,
        ..chunk(None)
    });
    assert_eq!(text(s.at(50, Duration::ZERO)).as_deref(), Some("seis"));
}
