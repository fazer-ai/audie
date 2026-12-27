//! The table over what the runs measured.
//!
//! In `measured.json`, `answer` and `app` are what the app said, `window` is the
//! window on the stage, `seen` the word on the screenshot (its letters, tighter
//! than its rectangle), and `asked_of_x11` where the prototype drew its own
//! guess, `prototype`, which the Shell then found where it was asked.

use serde::Deserialize;

use super::*;
use crate::space::Scale;
use crate::{Bounds, plausible};

type Numbers = [f64; 4];

#[derive(Deserialize)]
struct Measured {
    words: Vec<WordCase>,
    sizes: Vec<SizeCase>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WordCase {
    case: String,
    toolkit: String,
    windowing: String,
    layout: String,
    scale: f64,
    ratio: f64,
    window: Numbers,
    app: (f64, f64),
    answer: Numbers,
    seen: Numbers,
    prototype: Option<Numbers>,
    asked_of_x11: Option<Numbers>,
}

/// A window that the prototype did not find, at a scale it did not know.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SizeCase {
    case: String,
    windowing: String,
    layout: String,
    scale: f64,
    ratio: f64,
    app: (f64, f64),
    window: (f64, f64),
}

fn measured() -> Measured {
    serde_json::from_str(include_str!("measured.json")).unwrap()
}

fn rect<S: crate::space::Space>([x, y, w, h]: Numbers) -> Rect<S> {
    Rect::new(x, y, w, h)
}

fn windowing(name: &str) -> Windowing {
    match name {
        "wayland" => Windowing::Wayland,
        "x11" => Windowing::X11,
        other => panic!("{other}"),
    }
}

fn display(layout: &str, scale: f64, x11_ratio: f64) -> Display {
    let layout = match layout {
        "logical" => LayoutMode::Logical,
        "physical" => LayoutMode::Physical,
        other => panic!("{other}"),
    };
    Display {
        layout,
        scale,
        x11_ratio,
    }
}

impl WordCase {
    fn reading(&self) -> Reading {
        let toolkit = match self.toolkit.as_str() {
            "browser" => Toolkit::Browser,
            "gtk" => Toolkit::Gtk,
            "libre_office" => Toolkit::LibreOffice,
            other => panic!("{other}"),
        };
        Reading::of(toolkit, windowing(&self.windowing))
    }

    fn display(&self) -> Display {
        display(&self.layout, self.scale, self.ratio)
    }

    fn on_stage(&self) -> Rect<Stage> {
        self.reading().to_stage(
            rect(self.answer),
            self.app,
            &rect(self.window),
            &self.display(),
        )
    }

    /// The first answer of a browser, with no size.
    fn is_warming(&self) -> bool {
        self.answer[2] == 0.0
    }
}

#[test]
fn every_word_measured_lands_within_two_units() {
    let words = measured().words;
    let placed: Vec<_> = words.iter().filter(|w| !w.is_warming()).collect();
    assert_eq!(placed.len(), 72);
    for word in placed {
        let found = word.on_stage();
        let seen: Rect<Stage> = rect(word.seen);
        let left = found.x - seen.x;
        let middle = found.y + found.h / 2.0 - (seen.y + seen.h / 2.0);
        let right = found.max_x() - seen.max_x();
        for error in [left, middle, right] {
            assert!(
                error.abs() <= 2.0,
                "{}: off by {left:.1}, {middle:.1}, {right:.1}",
                word.case
            );
        }
    }
}

#[test]
fn a_browser_that_is_warming_up_gives_no_place() {
    let words = measured().words;
    let warming: Vec<_> = words.iter().filter(|w| w.is_warming()).collect();
    assert_eq!(warming.len(), 8);
    for word in warming {
        let window = rect(word.window);
        let bounds = Bounds {
            element: Some(window),
            visible: Some(window),
            screens: vec![Rect::new(0.0, 0.0, 1600.0, 1000.0)],
            scale: Scale::ONE,
        };
        assert_eq!(
            plausible::plausible(word.on_stage(), &bounds),
            Err(plausible::Implausible::Empty),
            "{}",
            word.case
        );
    }
}

#[test]
fn the_window_of_every_word_is_recognized_by_its_size() {
    for word in measured().words {
        let window = rect(word.window);
        let is_window = |window| word.reading().is_window(word.app, &window, &word.display());
        assert!(is_window(window), "{}", word.case);
        let wider = Rect::new(window.x, window.y, window.w + 200.0, window.h);
        assert!(!is_window(wider), "{}", word.case);
        let shorter = Rect::new(window.x, window.y, window.w, window.h - 200.0);
        assert!(!is_window(shorter), "{}", word.case);
    }
}

#[test]
fn a_window_in_other_units_is_recognized_too() {
    let sizes = measured().sizes;
    assert_eq!(sizes.len(), 6);
    for size in sizes {
        // Every toolkit gives its size in the same unit.
        let reading = Reading::of(Toolkit::Gtk, windowing(&size.windowing));
        let window = Rect::new(0.0, 0.0, size.window.0, size.window.1);
        let display = display(&size.layout, size.scale, size.ratio);
        assert!(
            reading.is_window(size.app, &window, &display),
            "{}",
            size.case
        );
        let unscaled = Display {
            scale: 1.0,
            x11_ratio: 1.0,
            ..display
        };
        assert!(
            !reading.is_window(size.app, &window, &unscaled),
            "{}",
            size.case
        );
    }
}

#[test]
fn the_marker_is_asked_of_x11_where_the_shell_shows_it() {
    let mut checked = 0;
    for word in measured().words {
        if let (Some(drawn), Some(asked)) = (word.prototype, word.asked_of_x11) {
            let x11 = word.display().to_x11(rect(drawn));
            assert_eq!(x11, rect(asked), "{}", word.case);
            checked += 1;
        }
    }
    assert_eq!(checked, 68);
}

#[test]
fn at_200_percent_in_pixels_an_app_answers_in_logical_units() {
    // Ubuntu 24.04 with its default settings. Worked out, not measured: only the
    // size of the windows was.
    let display = display("physical", 2.0, 1.0);
    let window: Rect<Stage> = Rect::new(185.0, 97.0, 930.0, 524.0);
    let app = (465.0, 262.0);
    let gtk = Reading::of(Toolkit::Gtk, Windowing::Wayland);
    assert_eq!(
        gtk.to_stage(Rect::new(196.0, 106.0, 45.0, 18.0), app, &window, &display),
        Rect::new(577.0, 309.0, 90.0, 36.0)
    );
    // A browser's pixels are already the stage's.
    let browser = Reading::of(Toolkit::Browser, Windowing::Wayland);
    assert_eq!(
        browser.to_stage(Rect::new(392.0, 212.0, 90.0, 36.0), app, &window, &display),
        Rect::new(577.0, 309.0, 90.0, 36.0)
    );
}

#[test]
fn an_x11_app_answers_in_the_pixels_of_xwayland() {
    let display = display("logical", 1.25, 2.0);
    let window: Rect<Stage> = Rect::new(96.0, 53.0, 682.0, 443.0);
    let reading = Reading::of(Toolkit::Browser, Windowing::X11);
    assert_eq!(reading.ask(), CoordType::Screen);
    // The window's corner is not added: the answer has it.
    let word = Rect::new(1220.0, 512.0, 174.0, 62.0);
    assert_eq!(
        reading.to_stage(word, (1364.0, 886.0), &window, &display),
        Rect::new(610.0, 256.0, 87.0, 31.0)
    );
}

#[test]
fn each_toolkit_is_asked_its_own_question() {
    let ask = |toolkit| Reading::of(toolkit, Windowing::Wayland).ask();
    assert_eq!(ask(Toolkit::Browser), CoordType::Screen);
    assert_eq!(ask(Toolkit::Gtk), CoordType::Window);
    assert_eq!(ask(Toolkit::LibreOffice), CoordType::Window);
}

#[test]
fn the_layout_mode_is_read_from_mutter() {
    assert_eq!(LayoutMode::from_dbus(1), Some(LayoutMode::Logical));
    assert_eq!(LayoutMode::from_dbus(2), Some(LayoutMode::Physical));
    assert_eq!(LayoutMode::from_dbus(3), None);
}

#[test]
fn the_xwayland_that_ends_the_desktop_gets_no_window() {
    assert!(!xwayland_takes_windows(12_401_010));
    assert!(!xwayland_takes_windows(12_401_004));
    assert!(xwayland_takes_windows(12_401_011));
    // Ubuntu 24.04.
    assert!(xwayland_takes_windows(12_302_006));
}
