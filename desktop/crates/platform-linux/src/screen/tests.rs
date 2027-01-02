use std::cell::{Cell, RefCell};
use std::fs;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use audie_user_text::UserText;

use super::pixels::{Stretch, around};
use super::refusal::{self, Answers, NO_NAME, unless_refused};
use super::shot::{file_of, take};
use super::*;

fn area(left: i32, top: i32, width: i32, height: i32) -> Area {
    Area {
        left,
        top,
        width,
        height,
    }
}

/// Each point has a number of its own.
fn picture(width: usize, height: usize) -> Picture {
    let points = (0..width * height)
        .flat_map(|at| [u8::try_from(at).unwrap(); 3])
        .collect();
    Picture {
        width,
        height,
        points,
    }
}

struct Desk {
    chosen: Option<Area>,
}

impl Screen for Desk {
    fn picture(&self, is_cancelled: &dyn Fn() -> bool) -> Result<Option<Picture>, PlatformError> {
        Ok((!is_cancelled()).then(|| picture(4, 3)))
    }

    fn choose(&self, _: &Picture, _: &dyn Fn() -> bool) -> Result<Option<Area>, PlatformError> {
        Ok(self.chosen)
    }
}

fn line(text: &str) -> Line {
    Line {
        text: UserText::new(text),
        left: 0.0,
        top: 0.0,
        width: 10.0,
        height: 2.0,
        words: Vec::new(),
    }
}

type Answer = Result<Option<String>, PlatformError>;

/// The answer, whether the person was told that the text is being looked for, and the picture it
/// was looked for in.
fn read(chosen: Option<Area>, found: &[&str]) -> (Answer, bool, Option<Picture>) {
    let seen = Arc::new(Mutex::new(None));
    let lines: Vec<_> = found.iter().map(|text| line(text)).collect();
    let find: FindLines = {
        let seen = Arc::clone(&seen);
        Box::new(move |picture, _| {
            *seen.lock().unwrap() = Some(picture.clone());
            Ok(Some(lines.clone()))
        })
    };
    let told = Cell::new(false);
    let answer = Reader::new(Desk { chosen }, find).read(&|| false, &|| told.set(true));
    let seen = seen.lock().unwrap().take();
    let answer = answer.map(|read| read.map(|read| read.text.into_exposed()));
    (answer, told.get(), seen)
}

#[test]
fn only_the_chosen_part_is_read() {
    let (answer, told, seen) = read(Some(area(1, 1, 2, 2)), &["Bom dia."]);
    assert_eq!(answer, Ok(Some("Bom dia.".to_owned())));
    assert!(told);
    let seen = seen.unwrap();
    assert_eq!((seen.width, seen.height), (2, 2));
    assert_eq!(seen.points, [[5; 3], [6; 3], [9; 3], [10; 3]].concat());
}

#[test]
fn giving_up_reads_nothing() {
    let (answer, told, seen) = read(None, &["Bom dia."]);
    assert_eq!(answer, Ok(None));
    assert!(!told && seen.is_none());
}

#[test]
fn a_part_with_no_text_says_so() {
    let (answer, ..) = read(Some(area(0, 0, 4, 3)), &[]);
    assert_eq!(answer, Err(PlatformError::NoText));
}

/// Deleted with what is in it when the test ends.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("audie-shot-{}-{name}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(&self.0)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

fn save(file: &Path, colors: png::ColorType, bytes: &[u8]) {
    let mut encoder = png::Encoder::new(BufWriter::new(fs::File::create(file).unwrap()), 2, 1);
    encoder.set_color(colors);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(bytes).unwrap();
}

#[test]
fn only_the_file_of_the_picture_is_deleted() {
    let folder = Folder::new("one");
    let of_the_person = folder.0.join("Screenshot.png");
    save(&of_the_person, png::ColorType::Rgb, &[9; 6]);
    let ours = folder.0.join("Screenshot-1.png");
    save(&ours, png::ColorType::Rgba, &[1, 2, 3, 255, 4, 5, 6, 255]);
    let picture = take(&ours).unwrap();
    assert_eq!((picture.width, picture.height), (2, 1));
    assert_eq!(picture.points, [1, 2, 3, 4, 5, 6]);
    assert_eq!(folder.names(), ["Screenshot.png"]);
}

#[test]
fn a_file_that_is_no_picture_is_deleted_too() {
    let folder = Folder::new("broken");
    let file = folder.0.join("Screenshot.png");
    fs::write(&file, "half of a picture").unwrap();
    assert!(take(&file).is_err());
    assert!(folder.names().is_empty());
}

#[test]
fn the_address_says_the_file_whatever_the_language() {
    let file = file_of("file:///home/jo%C3%A3o/Imagens/Captura%20de%20tela.png");
    assert_eq!(
        file.as_deref(),
        Some(Path::new("/home/joão/Imagens/Captura de tela.png"))
    );
    for address in [
        "https://a.example/b.png",
        "file://other/b.png",
        "file:///a%2",
        "",
    ] {
        assert_eq!(file_of(address), None, "{address}");
    }
}

#[test]
fn a_window_of_another_size_shows_all_of_the_picture() {
    let whole = picture(4, 2);
    let half = Stretch::new(&whole, (2, 1)).unwrap();
    let (bright, dark) = half.pixels(&whole);
    assert_eq!(bright, [0, 0, 0, 0, 2, 2, 2, 0]);
    assert_eq!(dark, [0, 0, 0, 0, 1, 1, 1, 0]);
    assert_eq!(half.on_picture(area(1, 0, 1, 1)), Some(area(2, 0, 2, 2)));

    let larger = Stretch::new(&whole, (6, 3)).unwrap();
    assert_eq!(larger.on_picture(area(0, 0, 6, 3)), Some(area(0, 0, 4, 2)));
    assert_eq!(larger.on_picture(area(1, 1, 2, 1)), Some(area(0, 0, 2, 2)));
    assert_eq!(Stretch::new(&whole, (0, 3)), None);
}

#[test]
fn what_is_out_of_the_new_area_is_drawn_once() {
    let whole = area(10, 10, 20, 20);
    assert_eq!(around(whole, None), [whole]);
    for hole in [
        area(15, 15, 5, 5),
        area(0, 0, 15, 15),
        area(20, 0, 5, 50),
        area(0, 0, 50, 50),
        area(100, 100, 5, 5),
    ] {
        let parts = around(whole, Some(hole));
        let is_in = |area: &Area, x: i32, y: i32| {
            (area.left..area.left + area.width).contains(&x)
                && (area.top..area.top + area.height).contains(&y)
        };
        for (x, y) in (0..60).flat_map(|x| (0..60).map(move |y| (x, y))) {
            let times = parts.iter().filter(|part| is_in(part, x, y)).count();
            let expected = is_in(&whole, x, y) && !is_in(&hole, x, y);
            assert_eq!(times, usize::from(expected), "{hole:?} at {x},{y}");
        }
    }
}

const APP: &str = "ai.fazer.reader";
const OWN: PlatformError = PlatformError::ScreenRefused { is_shared: false };
const SHARED: PlatformError = PlatformError::ScreenRefused { is_shared: true };

/// The answers GNOME keeps, and the ones it was told to forget.
#[derive(Default)]
struct Kept {
    refused: RefCell<Vec<&'static str>>,
    forgotten: RefCell<Vec<String>>,
}

impl Answers for Kept {
    fn names(&self) -> &[&str] {
        &[APP, NO_NAME]
    }

    fn is_refused(&self, name: &str) -> bool {
        self.refused.borrow().contains(&name)
    }

    fn forget(&self, name: &str) -> Result<(), PlatformError> {
        self.refused.borrow_mut().retain(|refused| *refused != name);
        self.forgotten.borrow_mut().push(name.to_owned());
        Ok(())
    }
}

fn refused_as(names: &[&'static str]) -> Kept {
    Kept {
        refused: RefCell::new(names.to_vec()),
        ..Kept::default()
    }
}

#[test]
fn asking_for_the_screen_keeps_a_refusal_and_takes_no_picture() {
    for (names, expected) in [(vec![APP], OWN), (vec![NO_NAME], SHARED)] {
        let kept = refused_as(&names);
        let asked = unless_refused(&kept, || -> Result<(), _> { panic!("a picture was taken") });
        assert_eq!(asked, Err(expected));
        assert!(kept.forgotten.borrow().is_empty());
    }
}

#[test]
fn a_no_to_the_question_is_a_refusal_and_stays() {
    let kept = Kept::default();
    let failed = || PlatformError::Failed {
        detail: String::new(),
    };
    let asked = unless_refused(&kept, || -> Result<(), _> {
        kept.refused.borrow_mut().push(NO_NAME);
        Err(failed())
    });
    assert_eq!(asked, Err(SHARED));
    assert!(kept.forgotten.borrow().is_empty());
    let other = unless_refused(&Kept::default(), || -> Result<(), _> { Err(failed()) });
    assert_eq!(other, Err(failed()));
}

#[test]
fn only_asking_again_forgets_and_only_what_was_refused() {
    let kept = refused_as(&[NO_NAME]);
    refusal::ask_again(&kept).unwrap();
    assert_eq!(*kept.forgotten.borrow(), [NO_NAME]);
    assert_eq!(refusal::refusal(&kept), None);
    assert_eq!(unless_refused(&kept, || Ok(1)), Ok(1));
}
