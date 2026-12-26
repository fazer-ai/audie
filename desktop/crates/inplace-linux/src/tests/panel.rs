use std::sync::{Arc, Mutex};

use audie_inplace::color::Rgba;
use audie_inplace::gnome::{Display, LayoutMode};
use audie_inplace::layout::{Layout, Shape};
use audie_inplace::palette::Appearance;
use audie_inplace::space::{Rect, Scale};
use audie_inplace::{Panel as _, PanelFrame, Upkeep as _, WindowRef};

use crate::Space;
use crate::panel::{Canvas, Source, Theme, panel};
use crate::picture::{Area, Picture};

#[derive(Debug, Clone, PartialEq)]
enum Call {
    Open(Area),
    /// The region, and where in it the picture is.
    Paint(Area, Option<Area>),
    Close,
}

#[derive(Clone, Default)]
struct Calls(Arc<Mutex<Vec<Call>>>);

impl Calls {
    fn add(&self, call: Call) {
        self.0.lock().unwrap().push(call);
    }

    fn take(&self) -> Vec<Call> {
        std::mem::take(&mut self.0.lock().unwrap())
    }
}

impl Canvas for Calls {
    fn open(&mut self, area: Area) {
        self.add(Call::Open(area));
    }

    fn paint(&mut self, region: Area, picture: Option<&Picture>) {
        self.add(Call::Paint(region, picture.map(|p| p.area)));
    }

    fn close(&mut self) {
        self.add(Call::Close);
    }
}

fn area(x: i32, y: i32, w: i32, h: i32) -> Area {
    Area { x, y, w, h }
}

/// A word at a place of a window at (100, 50).
fn word(x: f64, y: f64, x11_ratio: f64) -> PanelFrame<Space> {
    let source = Source {
        frame: Rect::new(100.0, 50.0, 800.0, 600.0),
        display: Display {
            layout: LayoutMode::Logical,
            scale: x11_ratio,
            x11_ratio,
        },
    };
    PanelFrame {
        layout: Layout {
            frame: Rect::new(x, y, 40.0, 20.0),
            shapes: vec![Shape {
                frame: Rect::new(1.0, 1.0, 38.0, 18.0),
                color: Rgba::hex(0xffd60a),
                radius: 3.0,
                outline: None,
                text: None,
            }],
        },
        window: WindowRef::new(source),
        scale: Scale::ONE,
    }
}

#[test]
fn a_word_is_wiped_and_the_next_one_drawn_at_once_in_a_window_that_stays() {
    let calls = Calls::default();
    let (mut panel, _upkeep) = panel(calls.clone(), Theme::default);
    panel.show(&word(200.0, 100.0, 1.0));
    assert_eq!(
        calls.take(),
        [
            // The source window, and a column more: a window as large as a monitor is taken for a
            // full screen app.
            Call::Open(area(99, 50, 801, 600)),
            Call::Paint(area(101, 50, 40, 20), Some(area(101, 50, 40, 20))),
        ]
    );
    panel.show(&word(260.0, 130.0, 1.0));
    assert_eq!(
        calls.take(),
        [Call::Paint(
            area(101, 50, 100, 50),
            Some(area(161, 80, 40, 20))
        )]
    );
}

#[test]
fn a_pause_wipes_the_word_and_the_end_closes_the_window() {
    let calls = Calls::default();
    let (mut panel, mut upkeep) = panel(calls.clone(), Theme::default);
    panel.show(&word(200.0, 100.0, 1.0));
    calls.take();
    panel.hide();
    panel.hide();
    assert_eq!(calls.take(), [Call::Paint(area(101, 50, 40, 20), None)]);
    upkeep.reading_ended();
    assert_eq!(calls.take(), [Call::Close]);
    upkeep.stop();
    assert_eq!(calls.take(), []);
    panel.show(&word(200.0, 100.0, 1.0));
    assert!(matches!(calls.take()[0], Call::Open(_)));
}

#[test]
fn a_source_that_moved_gets_a_window_of_its_own() {
    let calls = Calls::default();
    let (mut panel, _upkeep) = panel(calls.clone(), Theme::default);
    panel.show(&word(200.0, 100.0, 1.0));
    calls.take();
    // The ratio changes when the user picks another scale.
    panel.show(&word(200.0, 100.0, 2.0));
    assert_eq!(
        calls.take(),
        [
            Call::Open(area(199, 100, 1601, 1200)),
            Call::Paint(area(201, 100, 80, 40), Some(area(201, 100, 80, 40))),
        ]
    );
}

#[test]
fn nothing_is_painted_outside_the_window() {
    let calls = Calls::default();
    let (mut panel, _upkeep) = panel(calls.clone(), Theme::default);
    panel.show(&word(880.0, 640.0, 1.0));
    assert_eq!(
        calls.take()[1],
        Call::Paint(area(781, 590, 20, 10), Some(area(781, 590, 40, 20)))
    );
}

#[test]
fn the_colors_are_read_once_a_segment() {
    let read = Arc::new(Mutex::new(0));
    let counter = Arc::clone(&read);
    let theme = move || {
        *counter.lock().unwrap() += 1;
        Theme {
            appearance: Appearance::Dark,
            ..Theme::default()
        }
    };
    let (mut panel, _upkeep) = panel(Calls::default(), theme);
    assert_eq!(panel.appearance(), Appearance::Dark);
    panel.show(&word(200.0, 100.0, 1.0));
    panel.show(&word(260.0, 100.0, 1.0));
    assert_eq!(*read.lock().unwrap(), 1);
}
