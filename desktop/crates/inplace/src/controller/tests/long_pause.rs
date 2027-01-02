//! A reading that was paused and forgotten.

use super::*;

const LONG: Duration = Duration::from_secs(30);

/// A text that is looked for on the screen.
fn looking() -> Setup {
    let s = Setup::new();
    s.grid.set(|g| g.looks = true);
    s
}

impl Setup {
    /// As [`Setup::at`], with the voice in another state.
    fn is(&mut self, state: PlaybackState, after: Duration) -> Option<Drawing<Stage>> {
        let now = self.t0 + after;
        let progress = ReadingProgress {
            read_id: 7,
            played: 150,
            sample_rate: 1000,
            state,
            latency_samples: 0,
        };
        self.c.on_progress(&progress, now);
        self.tick(after)
    }

    fn tick(&mut self, after: Duration) -> Option<Drawing<Stage>> {
        self.c.tick(self.t0 + after);
        self.c.platform.shown.last().cloned().flatten()
    }

    fn rests(&self) -> Vec<bool> {
        self.grid.state.lock().unwrap().rests.clone()
    }
}

#[test]
fn a_long_pause_takes_the_mark_away_until_the_reading_goes_on() {
    let mut s = looking();
    word(s.is(PlaybackState::Paused, Duration::ZERO));
    word(s.tick(LONG - ms(1)));
    assert!(s.rests().is_empty());
    assert_eq!(s.tick(LONG), None);
    s.grid.set(|g| g.bounds_asked = 0);
    assert_eq!(s.tick(LONG * 100), None);
    assert_eq!(s.grid.state.lock().unwrap().bounds_asked, 0);
    assert_eq!(s.rests(), [true]);
    // The bar stays as it was.
    assert_eq!(s.active(), [true]);
    word(s.is(PlaybackState::Playing, LONG * 101));
    assert_eq!(s.rests(), [true, false]);
    // The next pause is a new one.
    word(s.is(PlaybackState::Paused, LONG * 102));
    word(s.tick(LONG * 103 - ms(1)));
    assert_eq!(s.tick(LONG * 103), None);
}

#[test]
fn after_a_long_pause_the_bar_takes_a_text_that_is_not_there() {
    let mut s = looking();
    s.is(PlaybackState::Paused, Duration::ZERO);
    s.tick(LONG);
    s.grid
        .set(|g| g.occluders = vec![Rect::new(0.0, 0.0, 1000.0, 1000.0)]);
    assert_eq!(s.is(PlaybackState::Playing, LONG * 2), None);
    assert_eq!(s.active(), [true]);
    assert_eq!(s.tick(LONG * 2 + ms(1000)), None);
    assert_eq!(s.active(), [true, false]);
}

#[test]
fn waiting_for_the_voice_is_not_a_pause() {
    let mut s = looking();
    word(s.is(PlaybackState::Starved, Duration::ZERO));
    word(s.tick(LONG * 2));
    // Nor is it a part of one.
    s.is(PlaybackState::Paused, LONG * 2);
    s.is(PlaybackState::Playing, LONG * 2 + ms(20_000));
    s.is(PlaybackState::Paused, LONG * 2 + ms(20_100));
    word(s.tick(LONG * 3));
    assert!(s.rests().is_empty());
}

#[test]
fn a_text_that_is_not_looked_for_keeps_its_mark() {
    let mut s = Setup::new();
    word(s.is(PlaybackState::Paused, Duration::ZERO));
    word(s.tick(LONG * 100));
}

#[test]
fn a_segment_that_comes_in_a_long_pause_rests_too() {
    let mut s = looking();
    s.is(PlaybackState::Paused, Duration::ZERO);
    s.tick(LONG);
    s.c.on_segment(&segment(true));
    assert_eq!(s.tick(LONG * 2), None);
    assert_eq!(s.rests(), [true, true]);
    word(s.is(PlaybackState::Playing, LONG * 3));
    assert_eq!(s.rests(), [true, true, false]);
}

#[test]
fn a_reading_that_is_over_in_a_long_pause_lets_go_of_its_text() {
    let ends: [fn(&mut Controller<Recorder>); 3] = [
        |c| c.on_ended(&ended()),
        Controller::turn_off,
        |c| {
            c.platform.read = Read::Copy;
            c.on_segment(&ReadingSegment {
                read_id: 8,
                ..segment(true)
            });
        },
    ];
    for end in ends {
        let mut s = looking();
        s.is(PlaybackState::Paused, Duration::ZERO);
        s.tick(LONG);
        let held = Arc::strong_count(&s.grid.state);
        end(&mut s.c);
        assert_eq!(Arc::strong_count(&s.grid.state), held - 1);
        assert_eq!(s.rests(), [true]);
    }
}

/// As when there is no device to play on.
#[test]
fn a_reading_paused_before_its_first_sound_rests_too() {
    let mut s = looking();
    let t0 = s.t0;
    s.c.on_pause(7, true, t0);
    s.tick(LONG - ms(1));
    assert!(s.rests().is_empty());
    s.tick(LONG);
    assert_eq!(s.rests(), [true]);
    s.c.on_pause(7, false, t0 + LONG * 2);
    assert_eq!(s.rests(), [true, false]);
    word(s.is(PlaybackState::Playing, LONG * 2 + ms(100)));
}

#[test]
fn nobody_asks_for_the_first_word_in_a_rest() {
    let grid = Grid::new();
    grid.set(|g| (g.looks, g.warming, g.empty_rects) = (true, true, true));
    let mut s = Setup::over(grid);
    let t0 = s.t0;
    s.c.on_pause(7, true, t0);
    s.tick(LONG);
    s.grid.set(|g| g.bounds_asked = 0);
    s.tick(LONG * 2);
    assert_eq!(s.grid.state.lock().unwrap().bounds_asked, 0);
}

#[test]
fn a_voice_that_takes_long_to_begin_is_not_a_pause() {
    let mut s = looking();
    s.tick(LONG * 2);
    assert!(s.rests().is_empty());
    // Nor is another reading that was paused.
    let t0 = s.t0;
    s.c.on_pause(8, true, t0);
    s.tick(LONG * 2);
    assert!(s.rests().is_empty());
}
