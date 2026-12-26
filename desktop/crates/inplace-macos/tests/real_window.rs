//! The real panel, over windows of this program.
//!
//! `cargo test -p audie-inplace-macos --features real-window --test real_window -- --ignored`
//!
//! It needs a session, so without `--ignored` it does nothing. Its windows are far off every screen
//! and never take the focus. The main thread runs its loop, as in the app.

#![cfg(target_os = "macos")]
#![allow(
    dead_code,
    unused_imports,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::print_stdout,
    reason = "a test without the standard harness, that uses a part of the crate"
)]

// The parts under test, which the crate does not show.
#[path = "../src/font_guess.rs"]
mod font_guess;
#[path = "../src/host.rs"]
mod host;
#[path = "../src/marker.rs"]
mod marker;
#[path = "../src/panel.rs"]
mod panel;
#[path = "../src/sys/mod.rs"]
mod sys;

use std::time::{Duration, Instant};

use audie_inplace::color::Rgba;
use audie_inplace::layout::{Layout, Shape};
use audie_inplace::space::{AxPoints, Rect, Scale};
use audie_inplace::{Panel, PanelFrame, WindowRef};
use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSPanel, NSWindow,
    NSWindowStyleMask,
};
use objc2_core_foundation::{
    CFArray, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize,
};
use objc2_core_graphics::{CGWindowListCopyWindowInfo, CGWindowListOption};
use objc2_foundation::{NSDate, NSRunLoop};

use host::{WindowNumber, Windows};
use panel::MacPanel;
use sys::Mac;

/// Far to the left of every screen.
const FAR: f64 = -20_000.0;

fn main() {
    if !std::env::args().any(|arg| arg == "--ignored") {
        println!("real_window: ignored, it needs a session");
        return;
    }
    let main = MainThreadMarker::new().expect("the main thread");
    let app = NSApplication::sharedApplication(main);
    app.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
    the_panel_goes_right_above_the_window(main);
    assert!(!app.isActive());
    println!("real_window: ok");
}

/// Runs the loop of the main thread until `done`.
fn run_until<T>(what: &str, mut done: impl FnMut() -> Option<T>) -> T {
    let limit = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(value) = done() {
            return value;
        }
        assert!(Instant::now() < limit, "{what}");
        NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(0.01));
    }
}

/// A window of an app, that nobody sees.
fn source(main: MainThreadMarker) -> Retained<NSPanel> {
    let window = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(main),
        CGRect::new(CGPoint::new(FAR, 0.0), CGSize::new(400.0, 300.0)),
        NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
        NSBackingStoreType::Buffered,
        false,
    );
    // An app that is not in front hides its panels, and this one never is.
    window.setHidesOnDeactivate(false);
    window.setAlphaValue(0.0);
    window.setIgnoresMouseEvents(true);
    window.orderBack(None);
    window
}

fn number(window: &NSWindow) -> WindowNumber {
    WindowNumber(u32::try_from(window.windowNumber()).unwrap())
}

/// The windows of this program, from the front to the back, as the window server has them. AppKit
/// has a list of its own, which is not in this order for windows off every screen.
fn order() -> Vec<WindowNumber> {
    let list = CGWindowListCopyWindowInfo(CGWindowListOption::OptionOnScreenOnly, 0).unwrap();
    #[allow(unsafe_code, reason = "the list is untyped")]
    // SAFETY: the list holds one dictionary per window, of strings to Core Foundation objects.
    let list =
        unsafe { CFRetained::cast_unchecked::<CFArray<CFDictionary<CFString, CFType>>>(list) };
    let number = |window: &CFDictionary<CFString, CFType>, key: &'static str| {
        let value = window.get(&CFString::from_static_str(key))?;
        value.downcast::<CFNumber>().ok()?.as_i64()
    };
    list.iter()
        .filter(|window| number(window, "kCGWindowOwnerPID") == Some(i64::from(std::process::id())))
        .filter_map(|window| number(&window, "kCGWindowNumber"))
        .map(|number| WindowNumber(u32::try_from(number).unwrap()))
        .collect()
}

fn frame(x: f64, over: WindowNumber) -> PanelFrame<AxPoints> {
    PanelFrame {
        layout: Layout {
            frame: Rect::new(x, 200.0, 40.0, 20.0),
            shapes: vec![Shape {
                frame: Rect::new(1.0, 1.0, 38.0, 18.0),
                color: Rgba::hex(0xffd60a),
                radius: 3.0,
                outline: None,
                text: None,
            }],
        },
        window: WindowRef::new(over),
        scale: Scale::ONE,
    }
}

fn the_panel_goes_right_above_the_window(main: MainThreadMarker) {
    let (back, front) = (source(main), source(main));
    front.orderFrontRegardless();
    let (below, above) = (number(&back), number(&front));
    let mut panel = MacPanel::new();
    let become_order = |what: &str, wanted: &[WindowNumber]| {
        run_until(what, || (order() == wanted).then_some(()));
    };

    panel.show(&frame(FAR, below));
    let ours = run_until("the panel shows", || {
        order().into_iter().find(|w| *w != below && *w != above)
    });
    become_order("it is right above its window", &[above, ours, below]);
    let place = Mac.window_state(ours).frame;
    assert_eq!(place, Some(Rect::new(FAR, 200.0, 40.0, 20.0)));

    // The app raises its window, and the panel goes back over it.
    panel.keep_above(&WindowRef::new(above));
    become_order("it follows its window", &[ours, above, below]);

    // Between points, it grows to whole ones. The window server gets the move and the order apart.
    panel.show(&frame(FAR + 50.5, below));
    let place = Rect::new(FAR + 50.0, 200.0, 41.0, 20.0);
    run_until("the panel moves", || {
        (Mac.window_state(ours).frame == Some(place)).then_some(())
    });
    become_order("it goes back down", &[above, ours, below]);

    panel.hide();
    become_order("the panel hides", &[above, below]);
    panel.show(&frame(FAR, below));
    become_order("the panel shows again", &[above, ours, below]);
    drop(panel);
    run_until("a dropped panel closes", || {
        Mac.window_state(ours).frame.is_none().then_some(())
    });
    back.close();
    front.close();
    println!("the panel: ok");
}
