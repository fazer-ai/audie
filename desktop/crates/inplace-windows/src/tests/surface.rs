use std::time::Duration;

use audie_inplace::space::{Physical, Rect};
use audie_inplace::{SurfaceError, TextSurface};

use super::fake::{APP, Fake, LETTER, LINE, WINDOW};
use crate::face::Face;
use crate::host::{LastSource, Look, PassageFont, Shown, Source, Window, covers, in_sight};
use crate::locate::locate;
use crate::surface::Surface;

fn surface(fake: &Fake) -> Surface<Fake> {
    let text = fake.world().text.clone();
    let located = locate(fake, Some(APP), &text).unwrap();
    Surface::new(fake.clone(), located)
}

fn arial(points: f64) -> Option<PassageFont> {
    Some(PassageFont {
        face: Face::new("Arial".into(), Some(700), false),
        points,
    })
}

#[test]
fn a_word_has_its_rectangle_and_its_text() {
    let fake = Fake::new("um dois três");
    let surface = surface(&fake);
    let expected = Rect::new(100.0 + 3.0 * LETTER, 100.0, 4.0 * LETTER, LINE);
    assert_eq!(surface.bounds(3..7), Ok(expected));
    assert_eq!(surface.string(3..7).unwrap(), "dois");
    assert_eq!(surface.string(2..3).unwrap(), "");
}

#[test]
fn the_rectangle_follows_a_scroll() {
    let fake = Fake::new("um\ndois\ntrês");
    let surface = surface(&fake);
    assert_eq!(surface.bounds(8..12).unwrap().y, 100.0 + 2.0 * LINE);
    fake.world().scrolled = LINE;
    assert_eq!(surface.bounds(8..12).unwrap().y, 100.0 + LINE);
}

#[test]
fn a_word_that_does_not_show_is_nowhere_and_not_an_error() {
    let fake = Fake::new("um\ndois");
    let surface = surface(&fake);
    fake.world().scrolled = LINE;
    assert!(surface.bounds(0..2).unwrap().is_empty());
    fake.world().one_pixel = true;
    assert!(surface.bounds(0..2).unwrap().is_empty());
}

#[test]
fn a_word_over_two_lines_is_marked_on_the_first() {
    let fake = Fake::new("um guarda-\nchuva");
    let surface = surface(&fake);
    let expected = Rect::new(100.0 + 3.0 * LETTER, 100.0, 7.0 * LETTER, LINE);
    assert_eq!(surface.bounds(3..16), Ok(expected));
}

#[test]
fn it_warms_up_until_the_first_rectangle_or_for_ten_seconds() {
    let fake = Fake::new("um dois");
    fake.world().rects_at = Duration::from_millis(500);
    let cold = surface(&fake);
    assert!(cold.warming());
    assert!(cold.bounds(0..2).unwrap().is_empty());
    assert!(cold.warming());
    fake.wait(Duration::from_millis(500));
    assert!(!cold.bounds(0..2).unwrap().is_empty());
    assert!(!cold.warming());

    let never = surface(&fake);
    fake.wait(Duration::from_millis(9_999));
    assert!(never.warming());
    fake.wait(Duration::from_millis(1));
    assert!(!never.warming());
}

#[test]
fn a_question_does_not_wait_for_a_slow_app() {
    let fake = Fake::new("um dois três");
    let surface = surface(&fake);
    fake.world().cost = Duration::from_millis(90);
    let before = fake.world().elapsed;
    assert_eq!(surface.bounds(3..7), Err(SurfaceError::Failed));
    let took = fake.world().elapsed - before;
    assert!(took <= Duration::from_millis(500), "{took:?}");
}

#[test]
fn the_font_goes_with_its_style_and_in_the_points_of_the_highlight() {
    let fake = Fake::new("um dois");
    fake.world().font = arial(12.0);
    let font = surface(&fake).font(0..2).unwrap();
    assert_eq!(Face::from_name(&font.name).unwrap().weight, 700);
    assert_eq!(font.size, 16.0);
    fake.world().font = None;
    assert!(surface(&fake).font(0..2).is_none());
}

#[test]
fn a_short_rectangle_of_the_old_edit_control_grows_to_the_line() {
    let fake = Fake::new("um dois");
    fake.world().font = arial(12.0);
    fake.world().scale = 2.0;
    let height = |framework, class| {
        fake.world().framework = framework;
        fake.world().class = class;
        surface(&fake).bounds(0..2).unwrap().h
    };
    // 32 pixels, and the lines of this desktop are half as tall again.
    assert_eq!(height("Win32", "Edit"), 48.0);
    assert_eq!(height("WinForm", "WindowsForms10.EDIT.app.0"), 48.0);
    assert_eq!(height("Win32", "RICHEDIT50W"), LINE);
    assert_eq!(height("Win32", "RichEditD2DPT"), LINE);
    assert_eq!(height("Chrome", "Edit"), LINE);
    fake.world().font = arial(2.0);
    assert_eq!(height("Win32", "Edit"), LINE);
}

#[test]
fn the_first_line_of_notepad_leaves_out_the_space_above_the_text() {
    let fake = Fake::new("um\ndois");
    fake.world().framework = "Win32";
    fake.world().class = "RichEditD2DPT";
    fake.world().scale = 1.5;
    fake.world().margin = 24.0;
    let notepad = surface(&fake);
    let line = |range| {
        let rect = notepad.bounds(range).unwrap();
        (rect.y, rect.h)
    };
    assert_eq!(line(0..2), (124.0, LINE));
    assert_eq!(line(3..7), (124.0 + LINE, LINE));
    // The second line, scrolled to the top of the window.
    fake.world().scrolled = 24.0 + LINE;
    assert_eq!(line(3..7), (100.0, LINE));

    fake.world().scrolled = 0.0;
    fake.world().class = "RICHEDIT50W";
    assert_eq!(surface(&fake).bounds(0..2).unwrap().h, LINE + 24.0);
}

#[test]
fn the_panel_learns_which_text_gdi_draws() {
    let fake = Fake::new("um");
    let gdi = |framework, class| {
        fake.world().framework = framework;
        fake.world().class = class;
        let window = surface(&fake).window_ref();
        let source = window.get::<Source>().unwrap();
        assert_eq!(source.window, WINDOW);
        source.gdi_text
    };
    assert!(gdi("Win32", "Edit"));
    assert!(gdi("Win32", "RICHEDIT50W"));
    assert!(!gdi("Win32", "RichEditD2DPT"));
    assert!(!gdi("WPF", "TextBox"));
}

#[test]
fn a_panel_that_was_refused_gives_the_text_back() {
    let fake = Fake::new("um");
    let surface = surface(&fake);
    assert!(surface.window().onscreen);
    surface.window_ref().get::<Source>().unwrap().refuse();
    assert!(!surface.window().onscreen);
}

/// The window under a picture is looked up many times in a second.
#[test]
fn a_panel_that_was_refused_stays_so_while_the_window_is_the_same() {
    let last = LastSource::default();
    last.of(WINDOW).refuse();
    assert!(last.of(WINDOW).refused());
    assert!(!last.of(Window(WINDOW.0 + 1)).refused());
}

#[test]
fn what_shows_of_the_element_is_cut_by_its_window() {
    let fake = Fake::new("um");
    fake.world().scale = 1.5;
    let bounds = surface(&fake).bounds_context();
    let element: Rect<Physical> = Rect::new(100.0, 100.0, 2000.0, 300.0);
    assert_eq!(bounds.element, Some(element));
    assert_eq!(bounds.visible, Some(Rect::new(100.0, 100.0, 990.0, 300.0)));
    assert_eq!(bounds.scale.factor(), 1.5);
}

#[test]
fn a_word_that_was_not_there_is_looked_for_after_a_refresh() {
    let fake = Fake::new("um dois");
    let surface = surface(&fake);
    fake.world().text = "um ????".into();
    assert_eq!(surface.bounds(3..7), Err(SurfaceError::Failed));
    fake.world().text = "um dois".into();
    assert_eq!(surface.bounds(3..7), Err(SurfaceError::Failed));
    surface.bounds_context();
    assert!(surface.bounds(3..7).is_ok());
}

#[test]
fn a_window_of_this_app_is_only_where_no_other_app_is_over_it() {
    let window = |is_ours, look, frame| Shown {
        window: WINDOW,
        frame,
        is_ours,
        look,
    };
    let ours = window(true, Look::Unknown, Rect::new(0.0, 0.0, 100.0, 100.0));
    let browser = window(false, Look::Opaque, Rect::new(-10.0, -10.0, 200.0, 200.0));
    assert_eq!(in_sight(&[ours, browser]), [ours.frame]);
    assert_eq!(in_sight(&[browser, ours]), []);
    for look in [Look::Clear, Look::Unknown] {
        let over = window(false, look, browser.frame);
        assert_eq!(in_sight(&[over, ours]), [ours.frame]);
    }

    // What is left of it is all of it but what is under the other two.
    let corner = window(false, Look::Opaque, Rect::new(60.0, 60.0, 80.0, 80.0));
    let hole = window(false, Look::Opaque, Rect::new(20.0, 20.0, 10.0, 10.0));
    let left = in_sight(&[corner, hole, ours]);
    for (x, y) in (0..100).flat_map(|x| (0..100).map(move |y| (x, y))) {
        let point = Rect::new(f64::from(x), f64::from(y), 1.0, 1.0);
        let is_over = corner.frame.intersects(&point) || hole.frame.intersects(&point);
        let times = left.iter().filter(|part| part.intersects(&point)).count();
        assert_eq!(times, usize::from(!is_over), "{x}, {y}");
    }
}

const PAGE: Rect<Physical> = Rect::new(0.0, 0.0, 400.0, 200.0);

/// A window over `PAGE`, numbered by its place from the left.
fn over(x: i16, is_ours: bool, look: Look) -> Shown {
    Shown {
        window: Window(x.into()),
        frame: Rect::new(f64::from(x), 0.0, 100.0, 100.0),
        is_ours,
        look,
    }
}

#[test]
fn only_a_window_of_another_app_that_hides_what_is_behind_covers_a_text() {
    let (browser, editor) = (over(20, false, Look::Opaque), over(40, false, Look::Opaque));
    let (bar, overlay) = (over(0, true, Look::Opaque), over(0, false, Look::Clear));
    let beside = over(400, false, Look::Opaque);
    let found = covers(&[overlay, browser, bar, editor, beside], &PAGE, |_, _| {
        panic!("nothing to ask")
    });
    assert_eq!(found, [browser.frame, editor.frame]);
}

#[test]
fn a_window_that_may_be_clear_covers_a_text_when_it_takes_a_click_over_it() {
    let found = |windows: &[Shown], gets: isize, expected: (f64, f64)| {
        covers(windows, &PAGE, |x, y| {
            assert_eq!((x, y), expected);
            Some(Window(gets))
        })
    };
    let drawn = over(20, false, Look::Unknown);
    assert_eq!(found(&[drawn], 20, (70.0, 50.0)), [drawn.frame]);
    // The click goes to the page.
    assert_eq!(found(&[drawn], WINDOW.0, (70.0, 50.0)), []);
    // Only what is over the page counts.
    let partly = over(-60, false, Look::Unknown);
    assert_eq!(found(&[partly], -60, (20.0, 50.0)), [partly.frame]);

    // It is asked where nothing else gets the click: an app in front of it, or the bar.
    let browser = over(-20, false, Look::Opaque);
    let both = found(&[browser, drawn], 20, (100.0, 50.0));
    assert_eq!(both, [browser.frame, drawn.frame]);
    let bar = over(-20, true, Look::Unknown);
    assert_eq!(found(&[bar, drawn], 20, (100.0, 50.0)), [drawn.frame]);
    // There is no such place, and what hides it is already known.
    let same = over(20, false, Look::Opaque);
    let found = covers(&[same, drawn], &PAGE, |_, _| panic!("nothing to ask"));
    assert_eq!(found, [same.frame]);
}
