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
        shared: Arc<Shared<Physical>>,
        worker: FakeWorker,
        did: Receiver<Did>,
        t0: Instant,
    }

    impl Setup {
        fn new(due: Option<Duration>) -> Self {
            let t0 = Instant::now();
            let (tell, did) = channel();
            let shared = Arc::new(Shared::new(HighlightOptions::default()));
            let panel = FakePanel {
                did: tell.clone(),
                panics: false,
            };
            let upkeep = FakeUpkeep {
                did: tell.clone(),
                due: due.map(|due| t0 + due),
            };
            let on_change = Box::new(move |change| tell.send(Did::Change(change)).unwrap());
            let worker = Worker::new(shared.clone(), panel, upkeep, on_change as _, t0);
            Self {
                shared,
                worker,
                did,
                t0,
            }
        }

        /// The read began and its first word is on screen.
        fn reading() -> Self {
            let mut s = Self::new(None);
            s.shared.captures().look_for(TEXT, line);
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
        s.shared.captures().copied(TEXT);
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
        s.shared.captures().look_for("Outro texto.", line);
        s.worker.reading(segment(), s.t0);
        assert_eq!(s.did(), [in_place(false)]);
    }

    #[test]
    fn a_text_found_after_the_reading_began_is_drawn_over_from_then_on() {
        let mut s = Setup::new(None);
        let (appear, appeared) = channel::<()>();
        // As a window that starts to answer only after it was asked once.
        let mut looks = 0;
        s.shared.captures().look_for(TEXT, move |text| {
            looks += 1;
            if looks == 1 {
                return None;
            }
            appeared.recv().unwrap();
            line(text)
        });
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
        s.shared.captures().look_for(TEXT, move |text| {
            looks += 1;
            tell.send(looks).unwrap_or_default();
            (looks > 1).then(|| line(text)).flatten()
        });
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
        s.shared.captures().look_for(TEXT, line);
        s.shared.options().enabled = false;
        s.worker.reading(segment(), s.t0);
        assert_eq!(s.did(), [in_place(false)]);
        s.shared.options().enabled = true;
        s.worker.reading(segment(), s.t0);
        assert_eq!(s.did(), [in_place(true)]);
    }
}

mod selections {
    use super::*;

    fn captures() -> Captures<Physical> {
        Captures::default()
    }

    #[test]
    fn a_segment_waits_for_a_lookup_that_is_not_done() {
        let mut captures = captures();
        let (go, wait) = channel::<()>();
        captures.look_for(TEXT, move |text| {
            wait.recv().unwrap();
            line(text)
        });
        let selection = captures.take(TEXT).unwrap();
        let settling = thread::spawn(move || selection.settle(FAILURE_LIMIT).source);
        go.send(()).unwrap();
        assert!(matches!(
            settling.join().unwrap(),
            Source::Anchored { raw, .. } if raw.expose() == TEXT
        ));
    }

    #[test]
    fn a_lookup_that_never_answers_counts_as_no_path() {
        let mut captures = captures();
        let (stuck, wait) = channel::<()>();
        captures.look_for(TEXT, move |_| {
            // Ends when the test does.
            assert!(wait.recv().is_err());
            None
        });
        let selection = captures.take(TEXT).unwrap();
        let limit = Duration::from_millis(20);
        let started = Instant::now();
        assert!(matches!(selection.settle(limit).source, Source::NoPath));
        assert!(started.elapsed() >= limit);
        drop(stuck);
    }

    #[test]
    fn a_lookup_that_fails_is_not_waited_for() {
        let mut captures = captures();
        captures.look_for(TEXT, |_| panic!("the lookup fails, as the test asked"));
        let selection = captures.take(TEXT).unwrap();
        let started = Instant::now();
        assert!(matches!(
            selection.settle(FAILURE_LIMIT).source,
            Source::NoPath
        ));
        assert!(started.elapsed() < FAILURE_LIMIT);
    }

    #[test]
    fn a_copied_selection_is_known_and_not_placed() {
        let mut captures = captures();
        captures.copied(TEXT);
        let selection = captures.take(TEXT).unwrap();
        assert!(matches!(
            selection.settle(FAILURE_LIMIT).source,
            Source::Copy
        ));
    }

    #[test]
    fn a_selection_is_matched_by_the_text_it_renders_to_and_taken_once() {
        let mut captures = captures();
        captures.copied("Um **dois** tres.");
        assert!(captures.take("Um **dois** tres.").is_none());
        assert!(captures.take(TEXT).is_some());
        assert!(captures.take(TEXT).is_none());
    }

    #[test]
    fn the_most_recent_of_two_equal_selections_is_taken_first() {
        let mut captures = captures();
        captures.copied(TEXT);
        captures.look_for(TEXT, line);
        let source = |s: Option<_>| -> Source<Physical> {
            let selection: super::captures::Selection<Physical> = s.unwrap();
            selection.settle(FAILURE_LIMIT).source
        };
        assert!(matches!(
            source(captures.take(TEXT)),
            Source::Anchored { .. }
        ));
        assert!(matches!(source(captures.take(TEXT)), Source::Copy));
    }

    #[test]
    fn only_the_last_four_selections_are_kept() {
        let mut captures = captures();
        for text in ["Um.", "Dois.", "Tres.", "Quatro.", "Cinco."] {
            captures.copied(text);
        }
        assert!(captures.take("Um.").is_none());
        for text in ["Dois.", "Tres.", "Quatro.", "Cinco."] {
            assert!(captures.take(text).is_some(), "{text}");
        }
    }
}

mod across_threads {
    use super::*;

    fn start(panics: bool) -> (Highlighter<Physical>, Receiver<Did>) {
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
