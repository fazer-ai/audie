use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};

use audie_inplace::palette::Appearance;
use audie_user_text::UserText;

use super::*;
use crate::view::{Passage, Tone, Words};
use crate::window::{Control, Picture, Spot};

#[derive(Default)]
struct Screen {
    scale: f64,
    up: Option<Picture>,
    controls: Vec<Control>,
    shown: usize,
    hidden: usize,
}

struct FakeWindow(Arc<Mutex<Screen>>);

impl BarWindow for FakeWindow {
    fn scale(&self) -> f64 {
        self.0.lock().unwrap().scale
    }

    fn show(&mut self, picture: Picture, controls: Vec<Control>, _spot: Spot) {
        let mut screen = self.0.lock().unwrap();
        screen.up = Some(picture);
        screen.controls = controls;
        screen.shown += 1;
    }

    fn hide(&mut self) {
        let mut screen = self.0.lock().unwrap();
        screen.up = None;
        screen.hidden += 1;
    }
}

struct Bench {
    show: Show,
    screen: Arc<Mutex<Screen>>,
    actions: Receiver<Action>,
    now: Instant,
}

impl Bench {
    fn new() -> Self {
        Self::with(Look::default())
    }

    fn with(look: Look) -> Self {
        let screen = Arc::new(Mutex::new(Screen {
            scale: 1.0,
            ..Screen::default()
        }));
        let (sender, actions) = mpsc::channel();
        let now = Instant::now();
        let mut show = Show::new(
            Box::new(FakeWindow(Arc::clone(&screen))),
            look,
            Box::new(move |action| sender.send(action).unwrap()),
            now,
        );
        show.receive(Message::Names(names("")), now);
        Self {
            show,
            screen,
            actions,
            now,
        }
    }

    fn send(&mut self, message: Message) {
        self.show.receive(message, self.now);
    }

    /// Runs as the thread would for `time`, and tells how many times it woke up.
    fn run(&mut self, time: Duration) -> usize {
        let end = self.now + time;
        let mut turns = 1;
        while let Some(next) = self.show.turn(self.now).filter(|next| *next <= end) {
            assert!(next > self.now, "a turn that asks for itself spins");
            self.now = next;
            turns += 1;
        }
        self.now = end;
        turns
    }

    fn settle(&mut self) {
        self.run(Duration::from_secs(1));
    }

    fn show(&mut self, view: View) {
        self.send(Message::Show(view));
        self.settle();
    }

    fn shown(&self) -> usize {
        self.screen.lock().unwrap().shown
    }

    fn picture(&self) -> Option<Picture> {
        self.screen.lock().unwrap().up.clone()
    }

    /// What a screen reader is told.
    fn controls(&self) -> Vec<(Action, String)> {
        let screen = self.screen.lock().unwrap();
        let controls = screen.controls.iter();
        controls.map(|c| (c.action, c.name.clone())).collect()
    }

    fn choose(&mut self, action: Action) {
        self.send(Message::Pointer(PointerEvent::Chosen(action)));
    }

    /// The middle of a button, in pixels of the picture up.
    fn button(&self, action: Action) -> (f64, f64) {
        let scene = self.show.scene.as_ref().unwrap();
        let origin = self.show.up.as_ref().unwrap().origin;
        let area = scene
            .content
            .items
            .iter()
            .find_map(|item| match item {
                Item::Button(button) if button.action == action => Some(button.area),
                _ => None,
            })
            .unwrap();
        (
            f64::from(origin.0 + (area.x + area.width / 2.0) * scene.scale),
            f64::from(origin.1 + (area.y + area.height / 2.0) * scene.scale),
        )
    }

    fn press(&mut self, (x, y): (f64, f64)) {
        self.send(Message::Pointer(PointerEvent::Pressed { x, y }));
    }

    fn release(&mut self, (x, y): (f64, f64)) {
        self.send(Message::Pointer(PointerEvent::Released { x, y }));
    }
}

fn names(language: &str) -> Names {
    let name = |name: &str| format!("{name}{language}");
    Names {
        pause: name("pause"),
        resume: name("resume"),
        stop: name("stop"),
        finish: name("finish"),
        cancel: name("cancel"),
        open_text: name("open"),
        close_text: name("close"),
    }
}

fn listening() -> View {
    View::Listening {
        hands_free: false,
        hint: None,
    }
}

fn reading(paused: bool) -> View {
    View::Reading {
        paused,
        words: Words::Elsewhere,
    }
}

fn aloud(text: &str) -> View {
    View::Reading {
        paused: false,
        words: Words::Open(Passage {
            text: Arc::new(UserText::new(text)),
            word: None,
        }),
    }
}

fn copied() -> Notice {
    Notice {
        text: "Copiado".into(),
        tone: Tone::Done,
        copy: None,
    }
}

#[test]
fn a_hidden_bar_never_wakes_up() {
    let mut bench = Bench::new();
    assert_eq!(bench.show.turn(bench.now), None);
    bench.show(listening());
    bench.send(Message::Hide);
    bench.settle();
    assert_eq!(bench.picture(), None);
    assert_eq!(bench.show.turn(bench.now), None);
    bench.send(Message::Level(0.9));
    assert_eq!(bench.show.turn(bench.now), None);
    assert_eq!(bench.screen.lock().unwrap().hidden, 1);
}

#[test]
fn a_bar_with_nothing_moving_draws_nothing_and_sleeps() {
    let mut bench = Bench::new();
    bench.show(reading(false));
    let shown = bench.shown();
    assert_eq!(bench.show.turn(bench.now), None);
    bench.show(reading(false));
    assert_eq!(bench.shown(), shown);
}

#[test]
fn it_draws_at_most_thirty_times_a_second_however_much_it_is_told() {
    let mut bench = Bench::new();
    bench.show(reading(false));
    let (x, y) = bench.button(Action::Stop);
    let shown = bench.shown();
    let start = bench.now;
    for step in 0..1_000 {
        bench.now = start + Duration::from_millis(step);
        bench.send(Message::Pointer(if (step / 40) % 2 == 0 {
            PointerEvent::Moved { x, y }
        } else {
            PointerEvent::Left
        }));
        bench.send(Message::Show(reading(step % 3 == 0)));
        bench.show.turn(bench.now);
    }
    let drawn = bench.shown() - shown;
    assert!((25..=30).contains(&drawn), "{drawn}");
}

#[test]
fn a_steady_voice_settles_the_meter() {
    let mut bench = Bench::new();
    bench.show(listening());
    bench.send(Message::Level(0.5));
    assert!(bench.run(Duration::from_secs(5)) < 60);
    assert_eq!(bench.show.turn(bench.now), None);
}

#[test]
fn a_click_asks_and_changes_nothing_by_itself() {
    let mut bench = Bench::new();
    bench.show(reading(false));
    let pause = bench.button(Action::Pause);
    bench.press(pause);
    assert!(bench.actions.try_recv().is_err());
    bench.release(pause);
    assert_eq!(bench.actions.try_recv(), Ok(Action::Pause));
    bench.show(reading(true));
    bench.press(pause);
    bench.release(pause);
    assert_eq!(bench.actions.try_recv(), Ok(Action::Resume));
}

#[test]
fn letting_go_away_from_the_button_is_a_change_of_mind() {
    let mut bench = Bench::new();
    bench.show(reading(false));
    let (pause, stop) = (bench.button(Action::Pause), bench.button(Action::Stop));
    bench.press(pause);
    bench.release(stop);
    bench.press((1.0, 1.0));
    bench.release(stop);
    assert!(bench.actions.try_recv().is_err());
}

#[test]
fn a_button_that_changed_under_a_press_does_not_answer() {
    let mut bench = Bench::new();
    bench.show(reading(false));
    let pause = bench.button(Action::Pause);
    bench.press(pause);
    bench.show(reading(true));
    bench.release(pause);
    assert!(bench.actions.try_recv().is_err());
}

#[test]
fn a_bar_going_away_takes_no_click() {
    let mut bench = Bench::new();
    bench.show(reading(false));
    let stop = bench.button(Action::Stop);
    bench.send(Message::Hide);
    bench.show.turn(bench.now);
    bench.press(stop);
    bench.release(stop);
    assert!(bench.actions.try_recv().is_err());
}

#[test]
fn a_button_under_the_pointer_is_drawn_another_way() {
    let mut bench = Bench::new();
    bench.show(reading(false));
    let plain = bench.picture();
    let (x, y) = bench.button(Action::Stop);
    bench.send(Message::Pointer(PointerEvent::Moved { x, y }));
    bench.settle();
    let hover = bench.picture();
    assert_ne!(plain, hover);
    bench.press((x, y));
    bench.settle();
    assert_ne!(bench.picture(), hover);
    bench.release((x, y));
    bench.send(Message::Pointer(PointerEvent::Left));
    bench.settle();
    assert_eq!(bench.picture(), plain);
}

#[test]
fn a_pointer_that_stays_follows_the_picture_as_it_grows() {
    let mut bench = Bench::new();
    bench.show(reading(false));
    let before = bench.picture().unwrap();
    bench.send(Message::Pointer(PointerEvent::Moved { x: 30.0, y: 30.0 }));
    bench.show(aloud(&"palavra ".repeat(60)));
    let after = bench.picture().unwrap();
    let (x, y) = bench.show.pointer.unwrap();
    assert_eq!(x, 30.0 + f64::from(after.width - before.width) / 2.0);
    assert_eq!(y, 30.0 + f64::from(after.height - before.height));
}

#[test]
fn a_notice_has_its_time_and_the_view_comes_back() {
    let mut bench = Bench::new();
    bench.show(reading(false));
    let view = bench.picture();
    bench.send(Message::Notice(copied(), Duration::from_secs(2)));
    bench.settle();
    assert_ne!(bench.picture(), view);
    // The same activity going on under it.
    bench.show(reading(false));
    assert_ne!(bench.picture(), view);
    bench.run(Duration::from_secs(2));
    assert_eq!(bench.picture(), view);
}

#[test]
fn a_notice_outlives_what_it_is_about_and_then_the_bar_goes_away() {
    let mut bench = Bench::new();
    bench.show(listening());
    bench.send(Message::Notice(copied(), Duration::from_secs(3)));
    bench.send(Message::Hide);
    bench.settle();
    assert!(bench.picture().is_some());
    bench.run(Duration::from_secs(3));
    assert_eq!(bench.picture(), None);
}

#[test]
fn news_ends_a_notice() {
    let mut bench = Bench::new();
    bench.show(reading(false));
    bench.send(Message::Notice(copied(), Duration::from_secs(60)));
    bench.settle();
    bench.show(listening());
    let after = bench.picture();
    let mut fresh = Bench::new();
    fresh.show(listening());
    assert_eq!(after, fresh.picture());
}

#[test]
fn the_text_follows_the_word_and_stays_between_two() {
    let text = (0..90).map(|n| format!("p{n:02} ")).collect::<String>();
    let mut bench = Bench::new();
    bench.show(aloud(&text));
    let top = bench.show.up.as_ref().unwrap().frame.scroll;
    let start = text.find("p70").unwrap();
    bench.send(Message::Word(Some(start..start + 3)));
    bench.settle();
    let scroll = bench.show.up.as_ref().unwrap().frame.scroll;
    assert_eq!(top, 0.0);
    assert!(scroll > 1.0);
    bench.send(Message::Word(None));
    bench.settle();
    assert_eq!(bench.show.up.as_ref().unwrap().frame.scroll, scroll);
    bench.show(aloud("outro texto"));
    assert_eq!(bench.show.up.as_ref().unwrap().frame.scroll, 0.0);
}

#[test]
fn a_change_of_look_or_scale_is_drawn() {
    let mut bench = Bench::new();
    bench.show(listening());
    let dark = bench.picture().unwrap();
    bench.send(Message::Look(Look {
        appearance: Appearance::Light,
        ..Look::default()
    }));
    bench.settle();
    let light = bench.picture().unwrap();
    assert_ne!(dark, light);
    bench.screen.lock().unwrap().scale = 2.0;
    bench.show(listening());
    assert_eq!(bench.picture().unwrap().width, 2 * light.width);
}

#[test]
fn with_reduced_motion_everything_is_there_at_once() {
    let mut bench = Bench::with(Look {
        reduced_motion: true,
        ..Look::default()
    });
    bench.send(Message::Show(View::Transcribing {
        label: "Transcrevendo".into(),
    }));
    assert_eq!(bench.show.turn(bench.now), None);
    let first = bench.picture();
    bench.settle();
    assert!(first.is_some());
    assert_eq!(bench.picture(), first);
    bench.send(Message::Hide);
    bench.settle();
    assert_eq!(bench.picture(), None);
}

#[test]
fn a_bar_told_to_come_back_while_leaving_does() {
    let mut bench = Bench::new();
    bench.show(listening());
    let there = bench.picture();
    bench.send(Message::Hide);
    bench.run(Duration::from_millis(60));
    bench.show(listening());
    assert_eq!(bench.picture(), there);
    assert_eq!(bench.screen.lock().unwrap().hidden, 0);
}

#[test]
fn opening_the_text_asks_and_the_same_button_closes_it() {
    let mut bench = Bench::new();
    bench.show(View::Reading {
        paused: false,
        words: Words::Closed,
    });
    let small = bench.picture().unwrap();
    let open = bench.button(Action::OpenText);
    bench.press(open);
    bench.release(open);
    assert_eq!(bench.actions.try_recv(), Ok(Action::OpenText));
    bench.send(Message::Pointer(PointerEvent::Left));
    bench.show(aloud(&"palavra ".repeat(60)));
    assert!(bench.picture().unwrap().height > small.height);
    let close = bench.button(Action::CloseText);
    bench.press(close);
    bench.release(close);
    assert_eq!(bench.actions.try_recv(), Ok(Action::CloseText));
}

#[test]
fn a_screen_reader_is_told_the_buttons_of_each_view_by_name() {
    let label = || String::from("Transcrevendo");
    let hands_free = View::Listening {
        hands_free: true,
        hint: None,
    };
    let closed = View::Reading {
        paused: true,
        words: Words::Closed,
    };
    let mut bench = Bench::new();
    for (view, expected) in [
        (listening(), vec![]),
        (
            hands_free,
            vec![(Action::Cancel, "cancel"), (Action::Stop, "finish")],
        ),
        (
            View::Transcribing { label: label() },
            vec![(Action::Cancel, "cancel")],
        ),
        (View::Inserting { label: label() }, vec![]),
        (
            reading(false),
            vec![(Action::Pause, "pause"), (Action::Stop, "stop")],
        ),
        (
            closed,
            vec![
                (Action::OpenText, "open"),
                (Action::Resume, "resume"),
                (Action::Stop, "stop"),
            ],
        ),
        (
            aloud("o texto"),
            vec![
                (Action::CloseText, "close"),
                (Action::Pause, "pause"),
                (Action::Stop, "stop"),
            ],
        ),
    ] {
        bench.show(view);
        let expected = expected.into_iter().map(|(a, name)| (a, name.to_owned()));
        assert_eq!(bench.controls(), expected.collect::<Vec<_>>());
    }
    let refused = Notice {
        copy: Some("Copiar texto".into()),
        ..copied()
    };
    bench.send(Message::Notice(refused, Duration::from_secs(2)));
    bench.settle();
    assert_eq!(
        bench.controls(),
        [(Action::Copy, "Copiar texto".to_owned())]
    );
}

#[test]
fn a_button_is_told_where_it_is_drawn() {
    let mut bench = Bench::new();
    for scale in [1.0, 2.0] {
        bench.screen.lock().unwrap().scale = scale;
        bench.show(reading(false));
        let stop = bench.button(Action::Stop);
        let controls = bench.screen.lock().unwrap().controls.clone();
        let area = controls.last().unwrap().area;
        assert_eq!(
            (area.width, area.height),
            (24.0 * scale as f32, 24.0 * scale as f32)
        );
        let middle = (area.x + area.width / 2.0, area.y + area.height / 2.0);
        assert_eq!((f64::from(middle.0), f64::from(middle.1)), stop);
    }
}

#[test]
fn the_names_change_with_the_language_of_the_app() {
    let mut bench = Bench::new();
    bench.show(reading(false));
    bench.send(Message::Names(names(" em português")));
    bench.settle();
    assert_eq!(bench.controls()[0].1, "pause em português");
}

#[test]
fn a_button_chosen_with_no_pointer_asks_as_a_click_does() {
    let mut bench = Bench::new();
    bench.show(reading(false));
    bench.choose(Action::Pause);
    assert_eq!(bench.actions.try_recv(), Ok(Action::Pause));
    bench.show(reading(true));
    // The one that was there a moment ago.
    bench.choose(Action::Pause);
    assert!(bench.actions.try_recv().is_err());
    bench.choose(Action::Resume);
    assert_eq!(bench.actions.try_recv(), Ok(Action::Resume));
}

#[test]
fn a_bar_going_away_has_no_button_left() {
    let mut bench = Bench::new();
    bench.choose(Action::Stop);
    bench.show(reading(false));
    bench.send(Message::Hide);
    bench.run(Duration::from_millis(60));
    assert!(bench.picture().is_some());
    assert_eq!(bench.controls(), []);
    bench.choose(Action::Stop);
    bench.settle();
    bench.choose(Action::Stop);
    assert!(bench.actions.try_recv().is_err());
}
