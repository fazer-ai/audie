//! A sentence of a text that is looked for on the screen, where nothing says that it moved.

use super::*;

fn rewritten() -> Setup {
    let s = Setup::with(Recorder::new(), true, Some(FallbackReason::LlmRewrite));
    s.grid.set(|g| g.looks = true);
    s
}

#[test]
fn a_sentence_that_is_not_there_anymore_loses_its_mark_and_has_it_back() {
    let mut s = rewritten();
    assert_eq!(lines(s.at(150, Duration::ZERO)).len(), 2);
    s.grid.set(|g| g.unseen = true);
    assert_eq!(s.at(160, ms(30)), None);
    assert_eq!(s.at(170, ms(1030)), None);
    assert_eq!(s.active(), [true, false]);
    s.grid.set(|g| g.unseen = false);
    assert_eq!(lines(s.at(180, ms(1060))).len(), 2);
    assert_eq!(s.active(), [true, false, true]);
}

#[test]
fn a_first_look_that_finds_nothing_does_not_hide_the_whole_sentence() {
    let mut s = rewritten();
    s.grid.set(|g| g.unseen = true);
    assert_eq!(s.at(150, Duration::ZERO), None);
    s.grid.set(|g| g.unseen = false);
    assert_eq!(lines(s.at(160, ms(30))).len(), 2);
}

/// The limits it is checked against may be others by then.
#[test]
fn after_a_long_pause_a_sentence_is_measured_as_if_it_was_new() {
    let long = Duration::from_secs(30);
    let mut s = rewritten();
    lines(s.at(150, Duration::ZERO));
    assert_eq!(s.at(150, long), None);
    s.grid.set(|g| g.scale = Scale::new(2.0));
    s.c.on_progress(
        &ReadingProgress {
            read_id: 7,
            played: 150,
            sample_rate: 1000,
            state: PlaybackState::Playing,
            latency_samples: 0,
        },
        s.t0 + long * 2,
    );
    s.c.tick(s.t0 + long * 2);
    let drawn = s.c.platform.shown.last().cloned().flatten();
    assert_eq!(drawn.map(|it| it.scale), Some(Scale::new(2.0)));
}
