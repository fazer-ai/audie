//! The host over a fake panel and a fake app. What follows a clock is checked on
//! the worker itself, with time moved by hand. What crosses threads goes through
//! the [`Highlighter`], and those tests wait for a message, never for time.

use std::ops::Range;
use std::sync::mpsc::{Receiver, Sender, channel};

use audie_timeline::{
    Granularity, PlaybackState, ReadingEndReason, TimedSpan, TimingSource, Utf16Index,
};

use super::worker::TICK;
use super::*;
use crate::controller::Source;
use crate::palette::Appearance;
use crate::plausible::Bounds;
use crate::space::{Physical, Rect, Scale};
use crate::surface::{SurfaceError, WindowRef, WindowState};
use crate::{InPlaceHighlight, PanelFrame};

/// Only bounds a test that is failing. A passing one never waits for it.
const FAILURE_LIMIT: Duration = Duration::from_secs(20);

const TEXT: &str = "Um dois tres.";

/// One line of text, 10 pixels per character.
struct Line;

impl TextSurface<Physical> for Line {
    fn bounds(&self, range: Range<u32>) -> Result<Rect<Physical>, SurfaceError> {
        let (start, end) = (f64::from(range.start), f64::from(range.end));
        Ok(Rect::new(start * 10.0, 100.0, (end - start) * 10.0, 16.0))
    }

    fn string(&self, range: Range<u32>) -> Result<String, SurfaceError> {
        let index = Utf16Index::new(TEXT);
        Ok(TEXT[index.to_byte(range.start)..index.to_byte(range.end)].to_string())
    }

    fn bounds_context(&self) -> Bounds<Physical> {
        Bounds {
            element: None,
            visible: None,
            screens: Vec::new(),
            scale: Scale::ONE,
        }
    }

    fn window(&self) -> WindowState<Physical> {
        WindowState {
            frame: Some(Rect::new(0.0, 0.0, 500.0, 500.0)),
            onscreen: true,
            occluders: Vec::new(),
        }
    }

    fn window_ref(&self) -> WindowRef {
        WindowRef::new(0x1234_isize)
    }
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "the shape of an answer that found the text"
)]
fn line(_text: &str) -> Option<Box<dyn TextSurface<Physical>>> {
    Some(Box::new(Line))
}

#[derive(Debug, PartialEq)]
enum Did {
    Show(PanelFrame<Physical>),
    KeepAbove(WindowRef),
    Hide,
    Change(InPlaceHighlight),
    UpkeepEnded,
    UpkeepIdle,
    UpkeepStop,
}

struct FakePanel {
    did: Sender<Did>,
    panics: bool,
}

impl FakePanel {
    fn tell(&self, did: Did) {
        self.did.send(did).unwrap();
    }
}

impl Panel<Physical> for FakePanel {
    fn show(&mut self, frame: &PanelFrame<Physical>) {
        self.tell(Did::Show(frame.clone()));
        assert!(!self.panics, "the panel fails, as the test asked");
    }

    fn keep_above(&mut self, window: &WindowRef) {
        self.tell(Did::KeepAbove(window.clone()));
    }

    fn hide(&mut self) {
        self.tell(Did::Hide);
    }

    fn appearance(&self) -> Appearance {
        Appearance::Light
    }
}

struct FakeUpkeep {
    did: Sender<Did>,
    due: Option<Instant>,
}

impl Upkeep for FakeUpkeep {
    fn reading_ended(&mut self) {
        self.did.send(Did::UpkeepEnded).unwrap();
    }

    fn idle(&mut self, _now: Instant) -> Option<Instant> {
        self.did.send(Did::UpkeepIdle).unwrap();
        self.due
    }

    fn stop(&mut self) {
        self.did.send(Did::UpkeepStop).unwrap();
    }
}

fn segment() -> ReadingEvent {
    ReadingEvent::Segment(ReadingSegment {
        read_id: 7,
        document_id: 7,
        segment: 0,
        display_text: TEXT.to_string(),
        spoken_from: 0,
        word_highlight: true,
    })
}

fn chunk() -> ReadingEvent {
    let span = |text_start, text_end, start, end| TimedSpan {
        text_start,
        text_end,
        start,
        end: Some(end),
        source: TimingSource::Engine,
        granularity: Granularity::Word,
    };
    ReadingEvent::Chunk(ChunkTimeline {
        read_id: 7,
        document_id: 7,
        segment: 0,
        chunk: 0,
        revision: 0,
        sample_rate: 1000,
        start: 0,
        end: Some(300),
        text_start: 0,
        text_end: 13,
        sentences: vec![span(0, 13, 0, 300)],
        words: vec![span(0, 2, 0, 100), span(3, 7, 100, 200)],
        fallback: None,
    })
}

fn paused_at(played: u64) -> ReadingEvent {
    ReadingEvent::Progress(ReadingProgress {
        read_id: 7,
        played,
        sample_rate: 1000,
        state: PlaybackState::Paused,
        latency_samples: 0,
    })
}

fn ended() -> ReadingEvent {
    ReadingEvent::Ended(ReadingEnded {
        read_id: 7,
        reason: ReadingEndReason::Finished,
    })
}

const fn in_place(active: bool) -> Did {
    Did::Change(InPlaceHighlight { read_id: 7, active })
}

/// The left edge of the frames shown: a word at column `c` is drawn 3 to the
/// left of `10 * c`.
fn left(did: &Did) -> f64 {
    match did {
        Did::Show(frame) => frame.layout.frame.x,
        other => panic!("not a frame: {other:?}"),
    }
}

mod worker_turns {
    use super::*;

    type FakeWorker =
        Worker<Physical, FakePanel, FakeUpkeep, Box<dyn FnMut(InPlaceHighlight) + Send>>;

    struct Setup {
        options: Arc<Mutex<HighlightOptions>>,
        worker: FakeWorker,
        did: Receiver<Did>,
        t0: Instant,
    }

    impl Setup {
        fn new(due: Option<Duration>) -> Self {
            let t0 = Instant::now();
            let (tell, did) = channel();
            let options = Arc::default();
            let panel = FakePanel {
                did: tell.clone(),
                panics: false,
            };
            let upkeep = FakeUpkeep {
                did: tell.clone(),
                due: due.map(|due| t0 + due),
            };
            let on_change = Box::new(move |change| tell.send(Did::Change(change)).unwrap());
            let worker = Worker::new(Arc::clone(&options), panel, upkeep, on_change as _, t0);
            Self {
                options,
                worker,
                did,
                t0,
            }
        }

        /// The read began and its first word is on screen.
        fn reading() -> Self {
            let mut s = Self::new(None);
            s.worker.selected(Selection::look_for(TEXT, line));
            for event in [segment(), chunk(), paused_at(50)] {
                s.worker.reading(event, s.t0);
            }
            s.worker.turn(s.t0);
            s
        }

        fn did(&self) -> Vec<Did> {
            self.did.try_iter().collect()
        }
    }

    #[test]
    fn a_reading_of_a_known_selection_is_drawn_over_it() {
        let s = Setup::reading();
        let did = s.did();
        assert_eq!(did[0], in_place(true));
        assert_eq!(left(&did[1]), -3.0);
        assert_eq!(did.len(), 2);
        let Did::Show(frame) = &did[1] else {
            unreachable!()
        };
        assert_eq!(frame.window, WindowRef::new(0x1234_isize));
    }

    #[test]
    fn a_frame_equal_to_the_last_one_is_not_shown_again() {
        let mut s = Setup::reading();
        s.did();
        s.worker.turn(s.t0 + TICK);
        assert_eq!(s.did(), [Did::KeepAbove(WindowRef::new(0x1234_isize))]);
        // The next word is another frame.
        s.worker.reading(paused_at(150), s.t0 + TICK);
        s.worker.turn(s.t0 + TICK * 2);
        assert_eq!(left(&s.did()[0]), 27.0);
    }

    #[test]
    fn a_panel_already_hidden_is_not_hidden_again() {
        let mut s = Setup::reading();
        s.did();
        // Between two words nothing is drawn.
        for turn in 1..4 {
            s.worker.reading(paused_at(250), s.t0 + TICK * turn);
            s.worker.turn(s.t0 + TICK * turn);
        }
        assert_eq!(s.did(), [Did::Hide]);
    }

    #[test]
    fn a_reading_is_ticked_no_more_often_than_the_tick() {
        let mut s = Setup::reading();
        s.did();
        assert_eq!(s.worker.wait(s.t0), Some(TICK));
        s.worker.turn(s.t0 + TICK / 2);
        assert_eq!(s.did(), []);
        // A late one is not made up for.
        let late = s.t0 + TICK * 10;
        assert_eq!(s.worker.wait(late), Some(Duration::ZERO));
        s.worker.turn(late);
        assert_eq!(s.did().len(), 1);
        assert_eq!(s.worker.wait(late), Some(TICK));
    }

    #[test]
    fn the_upkeep_is_asked_only_between_readings_and_when_it_is_due() {
        let due = Duration::from_secs(3);
        let mut s = Setup::new(Some(due));
        assert_eq!(s.worker.wait(s.t0), None);
        s.worker.selected(Selection::copied(TEXT));
        s.worker.reading(segment(), s.t0);
        s.worker.turn(s.t0);
        assert_eq!(s.did(), [in_place(false)]);
        s.worker.reading(ended(), s.t0);
        s.worker.turn(s.t0);
        assert_eq!(s.did(), [Did::UpkeepEnded, Did::UpkeepIdle]);
        assert_eq!(s.worker.wait(s.t0 + due / 3), Some(due * 2 / 3));
    }

    #[test]
    fn a_reading_of_no_known_selection_stays_out_of_the_app() {
        let mut s = Setup::new(None);
        s.worker.selected(Selection::look_for("Outro texto.", line));
        s.worker.reading(segment(), s.t0);
        assert_eq!(s.did(), [in_place(false)]);
    }

    #[test]
    fn a_text_found_after_the_reading_began_is_drawn_over_from_then_on() {
        let mut s = Setup::new(None);
        let (appear, appeared) = channel::<()>();
        // As a window that starts to answer only after it was asked once.
        let mut looks = 0;
        s.worker.selected(Selection::look_for(TEXT, move |text| {
            looks += 1;
            if looks == 1 {
                return None;
            }
            appeared.recv().unwrap();
            line(text)
        }));
        for event in [segment(), chunk(), paused_at(50)] {
            s.worker.reading(event, s.t0);
        }
        s.worker.turn(s.t0);
        assert_eq!(s.did(), [in_place(false)]);
        appear.send(()).unwrap();
        let limit = Instant::now() + FAILURE_LIMIT;
        let mut did = Vec::new();
        for turn in 1.. {
            s.worker.turn(s.t0 + TICK * turn);
            did.extend(s.did());
            if did.len() >= 2 {
                break;
            }
            assert!(Instant::now() < limit, "it was never found");
            thread::yield_now();
        }
        assert_eq!(did[0], in_place(true));
        assert_eq!(left(&did[1]), -3.0);
    }

    #[test]
    fn a_text_found_after_its_reading_ended_is_left_alone() {
        let mut s = Setup::new(None);
        let mut looks = 0;
        let (tell, looked) = channel();
        s.worker.selected(Selection::look_for(TEXT, move |text| {
            looks += 1;
            tell.send(looks).unwrap_or_default();
            (looks > 1).then(|| line(text)).flatten()
        }));
        s.worker.reading(segment(), s.t0);
        s.worker.reading(ended(), s.t0);
        // The lookup ends with the reading, and drops what it tells with.
        assert_eq!(looked.iter().collect::<Vec<_>>(), [1]);
        s.worker.turn(s.t0);
        assert!(!s.did().contains(&in_place(true)));
    }

    #[test]
    fn options_apply_at_the_next_segment() {
        let mut s = Setup::new(None);
        s.worker.selected(Selection::look_for(TEXT, line));
        lock(&s.options).enabled = false;
        s.worker.reading(segment(), s.t0);
        assert_eq!(s.did(), [in_place(false)]);
        lock(&s.options).enabled = true;
        s.worker.selected(Selection::look_for(TEXT, line));
        s.worker.reading(segment(), s.t0);
        assert_eq!(s.did(), [in_place(true)]);
    }
}

mod selections {
    use super::*;

    type Selected = Selection<Physical>;

    #[test]
    fn a_segment_waits_for_a_lookup_that_is_not_done() {
        let (go, wait) = channel::<()>();
        let selection = Selected::look_for(TEXT, move |text| {
            wait.recv().unwrap();
            line(text)
        });
        let settling = thread::spawn(move || selection.settle(FAILURE_LIMIT).source);
        go.send(()).unwrap();
        assert!(matches!(
            settling.join().unwrap(),
            Source::Anchored { raw, .. } if raw.expose() == TEXT
        ));
    }

    #[test]
    fn a_lookup_that_never_answers_counts_as_no_path() {
        let (stuck, wait) = channel::<()>();
        let selection = Selected::look_for(TEXT, move |_| {
            // Ends when the test does.
            assert!(wait.recv().is_err());
            None
        });
        let limit = Duration::from_millis(20);
        let started = Instant::now();
        assert!(matches!(selection.settle(limit).source, Source::NoPath));
        assert!(started.elapsed() >= limit);
        drop(stuck);
    }

    #[test]
    fn a_lookup_that_fails_is_not_waited_for() {
        let selection = Selected::look_for(TEXT, |_| panic!("the lookup fails, as the test asked"));
        let started = Instant::now();
        assert!(matches!(
            selection.settle(FAILURE_LIMIT).source,
            Source::NoPath
        ));
        assert!(started.elapsed() < FAILURE_LIMIT);
    }

    #[test]
    fn a_copied_selection_is_known_and_not_placed() {
        let selection = Selected::copied(TEXT);
        assert!(matches!(
            selection.settle(FAILURE_LIMIT).source,
            Source::Copy
        ));
    }

    #[test]
    fn a_selection_is_matched_by_the_text_it_renders_to() {
        let selection = Selected::copied("Um **dois** tres.");
        assert!(selection.displays(TEXT));
        assert!(!selection.displays("Um **dois** tres."));
    }
}

mod across_threads {
    use super::*;

    pub(super) fn start(panics: bool) -> (Highlighter<Physical>, Receiver<Did>) {
        let (tell, did) = channel();
        let panel = FakePanel {
            did: tell.clone(),
            panics,
        };
        let upkeep = FakeUpkeep {
            did: tell.clone(),
            due: None,
        };
        let highlighter =
            Highlighter::start(panel, upkeep, HighlightOptions::default(), move |change| {
                tell.send(Did::Change(change)).unwrap();
            })
            .unwrap();
        (highlighter, did)
    }

    fn read(highlighter: &Highlighter<Physical>) {
        highlighter.capture(TEXT, line);
        for event in [segment(), chunk(), paused_at(50)] {
            highlighter.reading(event);
        }
    }

    fn next(did: &Receiver<Did>) -> Did {
        loop {
            match did.recv_timeout(FAILURE_LIMIT).unwrap() {
                Did::KeepAbove(_) => {}
                other => return other,
            }
        }
    }

    #[test]
    fn a_reading_is_drawn_and_stopping_leaves_nothing_behind() {
        let (highlighter, did) = start(false);
        read(&highlighter);
        assert_eq!(next(&did), in_place(true));
        assert_eq!(left(&next(&did)), -3.0);
        drop(highlighter);
        assert_eq!(next(&did), Did::Hide);
        assert_eq!(next(&did), in_place(false));
        assert_eq!(next(&did), Did::UpkeepStop);
        // The worker is gone, and its panel with it.
        assert!(did.recv_timeout(FAILURE_LIMIT).is_err());
    }

    #[test]
    fn a_backend_that_panics_ends_the_highlight_and_not_the_app() {
        let (highlighter, did) = start(true);
        read(&highlighter);
        assert_eq!(next(&did), in_place(true));
        assert_eq!(left(&next(&did)), -3.0);
        assert_eq!(next(&did), Did::Hide);
        assert_eq!(next(&did), in_place(false));
        assert_eq!(next(&did), Did::UpkeepStop);
        // Still there to be called, with no effect.
        read(&highlighter);
    }

    #[test]
    fn waking_asks_the_upkeep_with_no_reading() {
        let (highlighter, did) = start(false);
        highlighter.wake();
        assert_eq!(next(&did), Did::UpkeepIdle);
    }

    #[test]
    fn the_options_are_the_ones_last_set() {
        let (highlighter, _did) = start(false);
        let off = HighlightOptions {
            enabled: false,
            ..HighlightOptions::default()
        };
        highlighter.set_options(off);
        assert_eq!(highlighter.options(), off);
    }
}

/// A surface may look at the screen for as long as it lives.
mod nothing_is_left {
    use super::*;

    const OFF: HighlightOptions = HighlightOptions {
        enabled: false,
        style: HighlightStyle::Marker,
        color: HighlightColor::Yellow,
    };

    struct Held {
        _life: Arc<()>,
    }

    impl TextSurface<Physical> for Held {
        fn bounds(&self, range: Range<u32>) -> Result<Rect<Physical>, SurfaceError> {
            Line.bounds(range)
        }
        fn string(&self, range: Range<u32>) -> Result<String, SurfaceError> {
            Line.string(range)
        }
        fn bounds_context(&self) -> Bounds<Physical> {
            Line.bounds_context()
        }
        fn window(&self) -> WindowState<Physical> {
            Line.window()
        }
        fn window_ref(&self) -> WindowRef {
            Line.window_ref()
        }
    }

    struct Setup {
        highlighter: Highlighter<Physical>,
        did: Receiver<Did>,
        life: Arc<()>,
    }

    impl Setup {
        fn new() -> Self {
            let (highlighter, did) = across_threads::start(false);
            Self {
                highlighter,
                did,
                life: Arc::default(),
            }
        }

        /// A selection that is found at the look `at`. What is given back hears of each look.
        fn capture(&self, at: u32) -> Receiver<u32> {
            let life = Arc::downgrade(&self.life);
            let (tell, looked) = channel();
            let mut looks = 0;
            self.highlighter.capture(TEXT, move |_| {
                looks += 1;
                tell.send(looks).unwrap_or_default();
                let _life = life.upgrade().filter(|_| looks >= at)?;
                Some(Box::new(Held { _life }) as Box<dyn TextSurface<Physical>>)
            });
            looked
        }

        fn is_found(&self) {
            self.wait("it was never found", |lives| lives > 1);
        }

        fn is_over(&self) {
            self.wait("something still has the text", |lives| lives == 1);
        }

        fn wait(&self, or: &str, until: impl Fn(usize) -> bool) {
            // Less than the next selections or the end of a lookup would take.
            let limit = Instant::now() + Duration::from_secs(5);
            while !until(Arc::strong_count(&self.life)) {
                assert!(Instant::now() < limit, "{or}");
                thread::sleep(Duration::from_millis(5));
            }
        }

        fn hears(&self, wanted: &Did) {
            // With a word on the screen something comes all the time.
            let limit = Instant::now() + Duration::from_secs(5);
            while self.did.recv_timeout(FAILURE_LIMIT).unwrap() != *wanted {
                assert!(Instant::now() < limit, "it never did {wanted:?}");
            }
        }
    }

    #[test]
    fn of_a_reading_that_ended() {
        let s = Setup::new();
        s.capture(1);
        s.highlighter.reading(segment());
        s.hears(&in_place(true));
        s.highlighter.reading(ended());
        s.is_over();
    }

    #[test]
    fn of_a_reading_that_ended_before_it_began() {
        let s = Setup::new();
        s.capture(1);
        s.is_found();
        s.highlighter.reading(ended());
        s.is_over();
    }

    #[test]
    fn of_a_reading_of_another_text() {
        let s = Setup::new();
        s.capture(1);
        s.is_found();
        let ReadingEvent::Segment(mut other) = segment() else {
            unreachable!()
        };
        other.display_text = "Outro texto.".to_owned();
        s.highlighter.reading(ReadingEvent::Segment(other));
        s.is_over();
    }

    #[test]
    fn of_a_selection_before_the_last() {
        let s = Setup::new();
        s.capture(1);
        s.is_found();
        s.highlighter.capture_copy("Outro texto.");
        s.is_over();
    }

    #[test]
    fn of_a_reading_with_another_over_it() {
        let s = Setup::new();
        s.capture(1);
        s.highlighter.reading(segment());
        s.hears(&in_place(true));
        s.highlighter.capture_copy("Outro texto.");
        let ReadingEvent::Segment(mut other) = segment() else {
            unreachable!()
        };
        (other.read_id, other.display_text) = (8, "Outro texto.".to_owned());
        s.highlighter.reading(ReadingEvent::Segment(other));
        s.is_over();
    }

    #[test]
    fn when_it_is_found_after_the_end() {
        let s = Setup::new();
        let looked = s.capture(2);
        s.highlighter.reading(segment());
        s.hears(&in_place(false));
        s.highlighter.reading(ended());
        // The lookup is over at once, and drops what it tells with.
        assert!(looked.iter().count() <= 2);
        s.is_over();
    }

    #[test]
    fn when_it_is_turned_off_before_the_reading_begins() {
        let s = Setup::new();
        s.capture(1);
        s.is_found();
        s.highlighter.set_options(OFF);
        s.is_over();
        s.highlighter.reading(segment());
        s.hears(&in_place(false));
    }

    #[test]
    fn when_it_is_turned_off_while_the_text_is_looked_for() {
        let s = Setup::new();
        let looked = s.capture(3);
        for event in [segment(), chunk(), paused_at(50)] {
            s.highlighter.reading(event);
        }
        s.hears(&in_place(false));
        s.highlighter.set_options(OFF);
        assert!(looked.iter().count() <= 3);
        // The reading goes on.
        thread::sleep(TICK * 4);
        s.is_over();
    }

    #[test]
    fn when_it_is_turned_off_while_the_word_is_marked() {
        let s = Setup::new();
        s.capture(1);
        for event in [segment(), chunk(), paused_at(50)] {
            s.highlighter.reading(event);
        }
        while !matches!(s.did.recv_timeout(FAILURE_LIMIT).unwrap(), Did::Show(_)) {}
        s.highlighter.set_options(OFF);
        s.hears(&Did::Hide);
        s.hears(&in_place(false));
        s.is_over();
    }

    #[test]
    fn when_the_app_is_closed() {
        let s = Setup::new();
        s.capture(1);
        for event in [segment(), chunk(), paused_at(50)] {
            s.highlighter.reading(event);
        }
        s.hears(&in_place(true));
        let Setup {
            highlighter, life, ..
        } = s;
        drop(highlighter);
        assert_eq!(Arc::strong_count(&life), 1);
    }

    #[test]
    fn when_the_app_is_closed_while_the_text_is_looked_for() {
        let s = Setup::new();
        let looked = s.capture(3);
        s.highlighter.reading(segment());
        s.hears(&in_place(false));
        let Setup {
            highlighter, life, ..
        } = s;
        drop(highlighter);
        assert!(looked.iter().count() <= 3);
        assert_eq!(Arc::strong_count(&life), 1);
    }

    #[test]
    fn after_the_worker_panicked() {
        let (highlighter, did) = across_threads::start(true);
        let s = Setup {
            highlighter,
            did,
            life: Arc::default(),
        };
        s.capture(1);
        for event in [segment(), chunk(), paused_at(50)] {
            s.highlighter.reading(event);
        }
        s.hears(&Did::UpkeepStop);
        s.is_over();
        s.capture(1);
        s.is_over();
        thread::sleep(TICK * 4);
        s.is_over();
    }
}
