//! Finding a font, with the fonts that come with every Mac and with made up ones.

use audie_inplace::font_match::Seen;
use audie_user_text::UserText;

use super::fake::{Fake, Node, face};
use crate::font_guess::{Guesser, SYSTEM_FAMILY};
use crate::host::{Style, Typefaces};
use crate::sys::Mac;

const WORDS: [&str; 16] = [
    "leitor",
    "destaca",
    "palavra",
    "que",
    "está",
    "sendo",
    "lida",
    "diretamente",
    "sobre",
    "texto",
    "original",
    "abrir",
    "outra",
    "janela",
    "parágrafo",
    "fronteiras",
];

fn style(size: f64) -> Style {
    Style {
        size,
        bold: false,
        italic: false,
    }
}

/// A word in a font of this Mac, as Chromium places it: rounded out to whole points.
fn seen(font: &str, size: f64, word: &str, height: f64) -> Seen {
    let widths = Mac.widths(font, size, &[&UserText::new(word)]).unwrap();
    Seen {
        w: widths[0].ceil() + 1.0,
        h: height,
    }
}

fn read(guesser: &mut Guesser, style: Style, font: &str, words: &[&str], height: f64) {
    for word in words {
        let seen = seen(font, style.size, word, height);
        guesser.add(style, UserText::new(*word), seen);
    }
}

fn found(guesser: &mut Guesser, style: Style, word: &str, seen: Seen) -> Option<String> {
    let font = guesser.font(&Mac, style, &UserText::new(word), seen);
    font.map(|font| font.name)
}

#[test]
fn a_georgia_page_is_found_to_be_in_georgia() {
    let mut guesser = Guesser::default();
    // Georgia 20 is 23 high in Chrome.
    read(&mut guesser, style(20.0), "Georgia", &WORDS, 23.0);
    let word = UserText::new("coração");
    let seen = seen("Georgia", 20.0, "coração", 23.0);
    let font = guesser.font(&Mac, style(20.0), &word, seen).unwrap();
    assert_eq!((font.name.as_str(), font.size), ("Georgia", 20.0));
    // It goes 4.38 under the baseline, which Chromium rounds.
    assert_eq!(font.baseline, Some(4.0));
}

#[test]
fn arial_and_helvetica_are_told_apart_by_line_height() {
    // At 16 points Arial is 17 high in Chrome, and Helvetica 18.
    for (font, height) in [("ArialMT", 17.0), ("Helvetica", 18.0)] {
        let mut guesser = Guesser::default();
        read(&mut guesser, style(16.0), font, &WORDS, height);
        let seen = seen(font, 16.0, "meio", height);
        assert_eq!(
            found(&mut guesser, style(16.0), "meio", seen).as_deref(),
            Some(font)
        );
    }
}

#[test]
fn a_page_in_the_system_font_is_drawn_in_it() {
    let bold = Style {
        bold: true,
        ..style(16.0)
    };
    for style in [style(16.0), bold] {
        let face = Mac.face(SYSTEM_FAMILY, style).unwrap();
        let height = face.ascent.round() + face.descent.round();
        let mut guesser = Guesser::default();
        read(&mut guesser, style, &face.name, &WORDS, height);
        let seen = seen(&face.name, 16.0, "meio", height);
        assert_eq!(found(&mut guesser, style, "meio", seen), Some(face.name));
    }
}

#[test]
fn a_lone_italic_word_takes_the_family_of_the_rest() {
    let mut guesser = Guesser::default();
    let italic = Style {
        italic: true,
        ..style(20.0)
    };
    read(&mut guesser, style(20.0), "Georgia", &WORDS, 23.0);
    read(&mut guesser, italic, "Georgia-Italic", &["itálico"], 23.0);
    let seen = seen("Georgia-Italic", 20.0, "itálico", 23.0);
    assert_eq!(
        found(&mut guesser, italic, "itálico", seen).as_deref(),
        Some("Georgia-Italic")
    );
}

#[test]
fn a_word_in_another_font_than_its_style_is_not_drawn_in_it() {
    let mut guesser = Guesser::default();
    read(&mut guesser, style(20.0), "Georgia", &WORDS, 23.0);
    let wide = Seen { w: 300.0, h: 23.0 };
    assert_eq!(found(&mut guesser, style(20.0), "palavra", wide), None);
    // Nor is one in a style that no word had.
    assert_eq!(found(&mut guesser, style(21.0), "palavra", wide), None);
}

#[test]
fn a_page_in_a_font_this_mac_lacks_is_not_drawn_on_a_chance_match() {
    let mut guesser = Guesser::default();
    for word in WORDS {
        let wide = Seen { w: 400.0, h: 23.0 };
        guesser.add(style(20.0), UserText::new(word), wide);
    }
    // With no point to spare, or a monospaced font lands on it too, and one word is enough for those.
    let mut chance = seen("Georgia", 20.0, "de", 23.0);
    chance.w -= 1.0;
    guesser.add(style(20.0), UserText::new("de"), chance);
    assert_eq!(found(&mut guesser, style(20.0), "de", chance), None);
}

#[test]
fn every_font_is_tried_only_when_the_common_ones_do_not_do() {
    let fake = Fake::new(vec![Node::default()]);
    fake.world().installed = vec![face("Georgia", 0.0), face("Rare", 0.0)];
    let read = |fake: &Fake| {
        let mut guesser = Guesser::default();
        for word in WORDS {
            let w = word.chars().count() as f64 * 10.0;
            guesser.add(style(16.0), UserText::new(word), Seen { w, h: 18.0 });
        }
        let word = UserText::new("lida");
        let seen = Seen { w: 40.0, h: 18.0 };
        guesser.font(fake, style(16.0), &word, seen).unwrap().name
    };
    assert_eq!(read(&fake), "Georgia");
    assert_eq!(fake.world().listed_families, 0);
    fake.world().installed.remove(0);
    assert_eq!(read(&fake), "Rare");
    assert_eq!(fake.world().listed_families, 1);
}

#[test]
fn a_font_is_the_one_asked_for_or_none() {
    assert!(Mac.face_named("No-Such-Font", 12.0).is_none());
    assert!(Mac.face("No Such Family", style(12.0)).is_none());
    // Monaco has no italic, and a slanted one is not what apps draw.
    let italic = Style {
        italic: true,
        ..style(12.0)
    };
    assert!(Mac.face("Monaco", style(12.0)).is_some());
    assert!(Mac.face("Monaco", italic).is_none());
    // A private name would come back as Times New Roman.
    let system = Mac.face_named(".SFNS-Bold", 12.0).unwrap();
    assert!(system.family.starts_with('.'), "{}", system.family);
    let families = Mac.families();
    assert!(families.iter().any(|family| family == "Georgia"));
    assert!(families.iter().all(|family| !family.starts_with('.')));
}

/// The main thread sets text at the same time as the thread of the highlight, and AppKit's own
/// lookups sometimes come back empty then.
#[test]
fn a_font_is_found_while_other_threads_look_for_fonts() {
    let missing: usize = std::thread::scope(|scope| {
        let look = |thread: u32| {
            let size = move |turn: u32| f64::from(10 + (thread + turn) % 40);
            let missing = move |turn: u32| {
                let by_family = Mac.face("Georgia", style(size(turn))).is_none();
                let by_name = Mac.face_named("ArialMT", size(turn)).is_none();
                usize::from(by_family) + 1000 * usize::from(by_name)
            };
            scope.spawn(move || (0..200).map(missing).sum::<usize>())
        };
        let threads: Vec<_> = (0..8).map(look).collect();
        threads.into_iter().map(|t| t.join().unwrap()).sum()
    });
    assert_eq!(missing, 0);
}
