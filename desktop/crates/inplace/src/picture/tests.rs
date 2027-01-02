use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use super::*;
use crate::space::AxPoints;

type Area = Rect<AxPoints>;

/// A screen of 300 by 200 points with two pixels in each, and a window on it.
struct Desk {
    bytes: Mutex<Vec<u8>>,
    window: Mutex<Area>,
    scrolls: AtomicU32,
    sees_under_the_mark: AtomicBool,
    /// How many times it was looked at.
    looks: AtomicU32,
    /// How many times nobody was to look at it for a while.
    rests: AtomicU32,
}

const WIDTH: usize = 600;
const HEIGHT: usize = 400;
const SCREEN: Area = Rect::new(-100.0, 50.0, 300.0, 200.0);
const WINDOW: WindowNumber = WindowNumber(7);

#[derive(Debug, PartialEq)]
struct WindowNumber(u32);

impl Desk {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            bytes: Mutex::new([255; 4].repeat(WIDTH * HEIGHT)),
            window: Mutex::new(Rect::new(0.0, 60.0, 180.0, 180.0)),
            scrolls: AtomicU32::new(0),
            sees_under_the_mark: AtomicBool::new(false),
            looks: AtomicU32::new(0),
            rests: AtomicU32::new(0),
        })
    }

    /// Draws `picture` with its corner at a pixel, as an app would.
    fn draw(&self, picture: &Picture, at: (usize, usize)) {
        let mut bytes = self.bytes.lock().unwrap();
        for y in 0..picture.height {
            let from = y * picture.width * 4;
            let to = ((at.1 + y) * WIDTH + at.0) * 4;
            let row = &picture.pixels[from..from + picture.width * 4];
            bytes[to..to + row.len()].copy_from_slice(row);
        }
    }

    /// Something of this app is over the screen there.
    fn cover(&self, area: Area) {
        let mut bytes = self.bytes.lock().unwrap();
        let (left, top) = (area.x - SCREEN.x, area.y - SCREEN.y);
        for y in (top * 2.0) as usize..((top + area.h) * 2.0) as usize {
            for x in (left * 2.0) as usize..((left + area.w) * 2.0) as usize {
                bytes[(y * WIDTH + x) * 4..][..4].copy_from_slice(&[255, 214, 10, 0]);
            }
        }
    }

    /// The mark of a sentence is there: what is under it is seen through its color.
    fn mark(&self, area: Area) {
        let mut bytes = self.bytes.lock().unwrap();
        let (left, top) = (area.x - SCREEN.x, area.y - SCREEN.y);
        for y in (top * 2.0) as usize..((top + area.h) * 2.0) as usize {
            for x in (left * 2.0) as usize..((left + area.w) * 2.0) as usize {
                let under = &mut bytes[(y * WIDTH + x) * 4..][..4];
                for (under, mark) in under.iter_mut().zip([255.0, 214.0, 10.0]) {
                    *under = (f64::from(*under) * 0.6 + mark * 0.4).round() as u8;
                }
                under[3] = 0;
            }
        }
    }

    fn clear(&self) {
        self.bytes.lock().unwrap().fill(255);
    }
}

impl Screens<AxPoints> for Desk {
    fn displays(&self) -> Vec<Display<AxPoints>> {
        vec![Display {
            frame: SCREEN,
            pixels: 2.0,
            scale: Scale::ONE,
        }]
    }

    fn pixels(&self, display: &Display<AxPoints>, area: Area) -> Option<Pixels> {
        self.looks.fetch_add(1, Ordering::Relaxed);
        let pixel = |place: f64| {
            assert_eq!(place.fract(), 0.0, "a system takes whole points");
            (place * 2.0) as usize
        };
        let (left, top) = (
            pixel(area.x - display.frame.x),
            pixel(area.y - display.frame.y),
        );
        let (width, height) = (pixel(area.w), pixel(area.h));
        let bytes = self.bytes.lock().unwrap();
        let row = |y: usize| {
            let from = ((top + y) * WIDTH + left) * 4;
            bytes[from..from + width * 4].to_vec()
        };
        Some(Pixels {
            width,
            height,
            bytes: (0..height).flat_map(row).collect(),
        })
    }

    fn rest(&self) {
        self.rests.fetch_add(1, Ordering::Relaxed);
    }

    fn window_on(&self, area: &Area) -> Option<WindowRef> {
        let window = self.window.lock().unwrap();
        window.intersects(area).then(|| WindowRef::new(WINDOW))
    }

    fn window_state(&self, window: &WindowRef) -> WindowState<AxPoints> {
        assert_eq!(window.get(), Some(&WINDOW));
        WindowState {
            frame: Some(*self.window.lock().unwrap()),
            onscreen: true,
            occluders: Vec::new(),
        }
    }

    fn scrolls(&self) -> u32 {
        self.scrolls.load(Ordering::Relaxed)
    }

    fn sees_under_the_mark(&self) -> bool {
        self.sees_under_the_mark.load(Ordering::Relaxed)
    }
}

/// Lines of `text` in a made up writing: each letter is five pixels wide, and has the bits of its
/// code in it. A word with an `_` has no place.
fn picture(text: &str) -> Arc<Picture> {
    let lines: Vec<&str> = text.split('\n').collect();
    let longest = lines.iter().map(|line| line.len()).max().unwrap();
    let (width, height) = (longest * 6 + 20, lines.len() * 20 + 10);
    let mut pixels = [255; 4].repeat(width * height);
    let mut words = Vec::new();
    for (row, line) in lines.iter().enumerate() {
        let top = row * 20 + 10;
        for (at, letter) in line
            .bytes()
            .enumerate()
            .filter(|(_, letter)| *letter != b' ')
        {
            for bit in 0..32 {
                let (x, y) = (at * 6 + 10 + bit % 4, top + bit / 4);
                if letter.wrapping_mul(37) >> (bit % 8) & 1 == 1 {
                    pixels[(y * width + x) * 4..][..3].fill(0);
                }
            }
        }
        for word in line
            .split(' ')
            .filter(|word| !word.is_empty() && !word.contains('_'))
        {
            let in_line = word.as_ptr() as usize - line.as_ptr() as usize;
            let start = word.as_ptr() as usize - text.as_ptr() as usize;
            words.push(Word {
                range: start..start + word.len(),
                left: (in_line * 6 + 10) as f64,
                top: top as f64,
                width: (word.len() * 6) as f64,
                height: 8.0,
            });
        }
    }
    Arc::new(Picture {
        width,
        height,
        pixels,
        words,
    })
}

const TEXT: &str = "one two three\nfour five six\nseven eight nine";

fn find(
    desk: &Arc<Desk>,
    text: &str,
    picture: &Arc<Picture>,
) -> Option<PictureText<AxPoints, Desk>> {
    PictureText::find(desk, text, picture, mpsc::channel().0)
}

fn found(desk: &Arc<Desk>, text: &str, picture: &Arc<Picture>) -> PictureText<AxPoints, Desk> {
    find(desk, text, picture).expect("it is on the screen")
}

fn place(of: &PictureText<AxPoints, Desk>, words: &str) -> Result<Area, SurfaceError> {
    let text = String::from_utf16(&of.text).unwrap();
    let start = u32::try_from(text.find(words).unwrap()).unwrap();
    of.bounds(start..start + u32::try_from(words.len()).unwrap())
}

#[test]
fn a_word_is_where_the_picture_is_on_the_screen() {
    let (desk, picture) = (Desk::new(), picture(TEXT));
    desk.draw(&picture, (221, 133));
    let text = found(&desk, TEXT, &picture);
    // The corner of the picture, the place of the word in it, and two pixels in a point.
    let (left, top) = (221.0 + 40.0, 133.0 + 30.0);
    let wanted = Rect::new(left / 2.0 - 100.0, top / 2.0 + 50.0, 12.0, 4.0);
    assert_eq!(place(&text, "five"), Ok(wanted));
    assert_eq!(text.string(14..18), Ok("four".to_owned()));
    assert_eq!(text.window_ref(), WindowRef::new(WINDOW));
}

#[test]
fn what_moved_on_the_screen_has_no_place_until_it_is_back() {
    let (desk, picture) = (Desk::new(), picture(TEXT));
    desk.draw(&picture, (200, 100));
    let text = found(&desk, TEXT, &picture);
    assert!(place(&text, "two").is_ok());
    // A page that goes up by one pixel.
    desk.clear();
    desk.draw(&picture, (200, 99));
    text.watch.look();
    for word in ["one", "two", "five", "nine"] {
        assert_eq!(place(&text, word), Err(SurfaceError::Failed), "{word}");
    }
    desk.clear();
    desk.draw(&picture, (200, 100));
    text.watch.look();
    assert!(place(&text, "two").is_ok());
}

#[test]
fn only_what_is_covered_has_no_place() {
    let (desk, page) = (Desk::new(), picture(TEXT));
    desk.draw(&page, (200, 100));
    let text = found(&desk, TEXT, &page);
    desk.draw(&picture("x"), (200, 100));
    text.watch.look();
    assert_eq!(place(&text, "one"), Err(SurfaceError::Failed));
    assert!(place(&text, "three").is_ok());
}

#[test]
fn another_word_in_the_same_place_is_not_the_one_that_was_read() {
    let (desk, page) = (Desk::new(), picture("total 120 pages"));
    desk.draw(&page, (200, 100));
    let text = found(&desk, "total 120 pages", &page);
    desk.draw(&picture("total 129 pages"), (200, 100));
    text.watch.look();
    assert_eq!(place(&text, "120"), Err(SurfaceError::Failed));
}

/// The next look at the screen is not there yet.
#[test]
fn a_scroll_and_a_window_that_moves_are_known_at_once() {
    let (desk, picture) = (Desk::new(), picture(TEXT));
    desk.draw(&picture, (200, 100));
    let text = found(&desk, TEXT, &picture);
    desk.scrolls.store(1, Ordering::Relaxed);
    assert_eq!(place(&text, "two"), Err(SurfaceError::Failed));
    text.watch.look();
    assert!(place(&text, "two").is_ok());
    desk.window.lock().unwrap().x += 1.0;
    assert_eq!(place(&text, "two"), Err(SurfaceError::Failed));
}

/// The system may take long to say what is on the screen.
#[test]
fn what_was_seen_a_while_ago_says_nothing() {
    let (desk, picture) = (Desk::new(), picture(TEXT));
    desk.draw(&picture, (200, 100));
    let text = found(&desk, TEXT, &picture);
    thread::sleep(OLD);
    assert_eq!(place(&text, "two"), Err(SurfaceError::Failed));
    text.watch.look();
    assert!(place(&text, "two").is_ok());
}

#[test]
fn a_word_with_no_letter_in_the_picture_is_nowhere() {
    let (desk, mut picture) = (Desk::new(), picture("one two three"));
    Arc::get_mut(&mut picture).unwrap().pixels.fill(255);
    assert!(find(&desk, "one two three", &picture).is_none());
    let screen = desk.pixels(&desk.displays()[0], SCREEN).unwrap();
    let find = find::words_on(&picture, &screen, (0, 0));
    assert_eq!(find(&picture.words[0]), Found::Seen(false));
}

#[test]
fn a_word_under_the_mark_is_there_while_what_is_around_it_is() {
    let (desk, page) = (Desk::new(), picture(TEXT));
    desk.draw(&page, (200, 100));
    let text = found(&desk, TEXT, &page);
    let place_of_mark = place(&text, "five").unwrap().outset(1.0, 1.0);
    desk.cover(place_of_mark);
    text.watch.look();
    assert!(place(&text, "five").is_ok());
    assert!(place(&text, "six").is_ok());
    desk.clear();
    desk.draw(&page, (200, 99));
    desk.cover(place_of_mark);
    text.watch.look();
    assert_eq!(place(&text, "five"), Err(SurfaceError::Failed));
}

const APART: &str = "one\n\n\n\n\nfour five six";

/// The mark covers all its letters, and only blank paper is left near it.
#[test]
fn a_word_far_from_the_others_is_there_while_they_are() {
    let (desk, page) = (Desk::new(), picture(APART));
    desk.draw(&page, (200, 100));
    let text = found(&desk, APART, &page);
    let place_of_mark = place(&text, "one").unwrap().outset(3.0, 2.0);
    for _ in 0..3 {
        desk.cover(place_of_mark);
        text.watch.look();
        assert!(place(&text, "one").is_ok());
    }
    desk.clear();
    desk.draw(&page, (200, 99));
    desk.cover(place_of_mark);
    text.watch.look();
    assert_eq!(place(&text, "one"), Err(SurfaceError::Failed));
    // It went away, so that it is back says nothing against the mark.
    desk.clear();
    text.watch.look();
    desk.draw(&page, (200, 100));
    text.watch.look();
    assert!(place(&text, "one").is_ok());
}

/// Otherwise the mark would come and go for as long as the word is said.
#[test]
fn a_word_that_is_there_only_without_the_mark_has_no_mark_again() {
    let (desk, page) = (Desk::new(), picture(TEXT));
    desk.draw(&page, (200, 100));
    let text = found(&desk, TEXT, &page);
    desk.cover(SCREEN);
    text.watch.look();
    assert_eq!(place(&text, "five"), Err(SurfaceError::Failed));
    desk.draw(&page, (200, 100));
    for _ in 0..2 {
        text.watch.look();
        assert_eq!(place(&text, "five"), Err(SurfaceError::Failed));
    }
}

/// The mark of a word and the one it comes from may be over all there is.
#[test]
fn a_picture_of_two_words_is_marked_only_where_the_screen_is_seen_under_the_mark() {
    let (desk, page) = (Desk::new(), picture("one two"));
    desk.draw(&page, (200, 100));
    assert!(find(&desk, "one two", &page).is_none());
    desk.sees_under_the_mark.store(true, Ordering::Relaxed);
    assert!(find(&desk, "one two", &page).is_some());
}

#[test]
fn a_picture_that_is_twice_or_not_at_all_on_the_screen_is_not_found() {
    let (desk, picture) = (Desk::new(), picture("one two three"));
    let is_found = || find(&desk, "one two three", &picture).is_some();
    assert!(!is_found());
    desk.draw(&picture, (220, 20));
    assert!(is_found());
    desk.draw(&picture, (220, 220));
    assert!(!is_found());
}

#[test]
fn a_picture_is_found_with_a_part_of_it_covered() {
    let (desk, page) = (Desk::new(), picture(TEXT));
    desk.draw(&page, (200, 100));
    desk.draw(&picture("xx"), (200, 100));
    let text = found(&desk, TEXT, &page);
    assert_eq!(place(&text, "one"), Err(SurfaceError::Failed));
    assert!(place(&text, "nine").is_ok());
}

#[test]
fn what_is_said_at_once_is_marked_at_once_when_it_is_in_one_line() {
    let (desk, words) = (Desk::new(), "one two thr_ee ten\nfour five six");
    let picture = picture(words);
    desk.draw(&picture, (200, 100));
    let text = found(&desk, words, &picture);
    let two = place(&text, "one two").unwrap();
    assert_eq!(
        two,
        place(&text, "one")
            .unwrap()
            .union(&place(&text, "two").unwrap())
    );
    // One of them has no sure place, and two are in different lines.
    assert_eq!(place(&text, "two thr_ee"), Err(SurfaceError::Failed));
    assert_eq!(place(&text, "two thr_ee ten"), Err(SurfaceError::Failed));
    assert_eq!(place(&text, "thr_ee"), Err(SurfaceError::Failed));
    assert_eq!(place(&text, "four five six").map(|all| all.h), Ok(4.0));
    assert_eq!(text.bounds(15..23), Err(SurfaceError::Failed));
}

#[test]
fn the_screen_is_looked_at_for_as_long_as_the_text_is_read() {
    let (desk, picture) = (Desk::new(), picture(TEXT));
    desk.draw(&picture, (200, 100));
    let text = locate(&desk, TEXT, &picture).expect("it is on the screen");
    assert!(text.bounds(0..3).is_ok());
    desk.clear();
    let until = Instant::now() + Duration::from_secs(5);
    while text.bounds(0..3).is_ok() {
        assert!(Instant::now() < until, "nobody looked");
        thread::sleep(Duration::from_millis(5));
    }
    drop(text);
    while Arc::strong_count(&picture) > 1 {
        assert!(Instant::now() < until, "the picture is still in memory");
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn nobody_looks_at_the_screen_after_the_reading() {
    let (desk, picture) = (Desk::new(), picture(TEXT));
    desk.draw(&picture, (200, 100));
    let text = locate(&desk, TEXT, &picture).expect("it is on the screen");
    let looks = || desk.looks.load(Ordering::Relaxed);
    let before = looks();
    let until = Instant::now() + Duration::from_secs(5);
    // Right after a look, so that none is halfway.
    while looks() == before {
        assert!(Instant::now() < until, "nobody looked");
        thread::sleep(Duration::from_millis(1));
    }
    thread::sleep(NEXT_LOOK / 4);
    let last = looks();
    drop(text);
    thread::sleep(NEXT_LOOK * 3);
    assert_eq!(looks(), last);
}

fn until(what: &str, is_so: impl Fn() -> bool) {
    let limit = Instant::now() + Duration::from_secs(5);
    while !is_so() {
        assert!(Instant::now() < limit, "{what}");
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn nobody_looks_at_the_screen_in_a_rest() {
    let (desk, picture) = (Desk::new(), picture(TEXT));
    desk.draw(&picture, (200, 100));
    let text = locate(&desk, TEXT, &picture).expect("it is on the screen");
    let looks = || desk.looks.load(Ordering::Relaxed);
    assert!(text.rest());
    until("nothing was let go", || {
        desk.rests.load(Ordering::Relaxed) == 1
    });
    let last = looks();
    thread::sleep(NEXT_LOOK * 4);
    assert_eq!(looks(), last);

    text.wake();
    until("the mark is not back", || text.bounds(0..3).is_ok());
    let again = looks();
    until("it looked only once", || looks() > again + 1);
    assert!(text.rest());
    until("it did not rest again", || {
        desk.rests.load(Ordering::Relaxed) == 2
    });
    // The thread ends with the text in a rest too.
    drop(text);
    until("the picture is still in memory", || {
        Arc::strong_count(&picture) == 1
    });
}

#[test]
fn a_sentence_is_in_sight_when_all_of_its_words_are() {
    let (desk, words) = (Desk::new(), "one two thr_ee ten\nfour five six");
    let page = picture(words);
    desk.draw(&page, (200, 100));
    let text = found(&desk, words, &page);
    // The third has no sure place, and is left out.
    let sentence = [0..3, 4..7, 8..14, 15..18, 19..23];
    let places = ["one", "two", "ten", "four"].map(|word| place(&text, word).unwrap());
    assert!(text.looks());
    assert_eq!(text.in_sight(&sentence), Some(places.to_vec()));
    // Something in the page is over its first word.
    desk.draw(&picture("x"), (200, 100));
    text.watch.look();
    assert_eq!(text.in_sight(&sentence), None);
    assert!(text.in_sight(&sentence[1..]).is_some());
    desk.scrolls.store(1, Ordering::Relaxed);
    assert_eq!(text.in_sight(&sentence[1..]), None);
}

#[test]
fn what_was_seen_before_a_rest_says_nothing_after_it() {
    let (desk, picture) = (Desk::new(), picture(TEXT));
    desk.draw(&picture, (200, 100));
    let text = found(&desk, TEXT, &picture);
    assert!(place(&text, "one").is_ok());
    // Nobody looks by itself here, so it is the same look.
    text.wake();
    assert_eq!(place(&text, "one"), Err(SurfaceError::Failed));
    text.watch.look();
    assert!(place(&text, "one").is_ok());
}

/// Whether the words of `text` are there at each look, with a mark over all of them, as a sentence
/// has. From the fourth look on, the page has `then` at a pixel instead.
fn marked(text: &str, then: Option<(&Arc<Picture>, (usize, usize))>) -> Vec<bool> {
    let desk = Desk::new();
    let page = picture(text);
    desk.draw(&page, (200, 100));
    let surface = found(&desk, text, &page);
    let words: Vec<Range<u32>> = text
        .split_whitespace()
        .map(|word| {
            let start = text.find(word).unwrap() as u32;
            start..start + word.len() as u32
        })
        .collect();
    let looks = (0..8).map(|look| {
        let places = surface.in_sight(&words).unwrap_or_default();
        desk.clear();
        match then {
            Some((other, at)) if look >= 3 => desk.draw(other, at),
            _ => desk.draw(&page, (200, 100)),
        }
        if let Some(all) = places.iter().copied().reduce(|a, b| a.union(&b)) {
            desk.mark(all);
        }
        surface.watch.look();
        !places.is_empty()
    });
    looks.collect()
}

#[test]
fn a_picture_of_one_sentence_keeps_its_mark() {
    for text in ["one two six ten", "one two\nsix ten"] {
        assert_eq!(marked(text, None), [true; 8], "{text:?}");
    }
}

#[test]
fn a_picture_of_one_sentence_has_no_mark_after_it_moves() {
    let text = "one two\nsix ten";
    let (page, other) = (picture(text), picture("red cup\nold map"));
    let gone = [true, true, true, true, false, false, false, false];
    for (what, then) in [
        ("blank paper", (&page, (200, 300))),
        ("a little lower", (&page, (200, 103))),
        ("a line lower", (&page, (200, 124))),
        ("another text", (&other, (200, 100))),
    ] {
        assert_eq!(marked(text, Some(then)), gone, "{what}");
    }
}
