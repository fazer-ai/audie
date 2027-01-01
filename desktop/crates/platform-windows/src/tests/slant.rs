use audie_platform::picture::{Line, text_of};

use crate::missed::Word;
use crate::picture::Picture;
use crate::slant::Reading;

const PAPER: u32 = 0x00FF_FFFF;
const INK: u32 = 0x0011_1111;

/// A word of each line, as Windows gives it: left, top, width, height.
type Seen = (&'static str, [f64; 4]);

/// The picture of a table of two columns, which is straight. Windows took it as turned by 11 degrees,
/// and the second number came beside the first word.
const STRAIGHT: [Seen; 6] = [
    ("Arroz", [30.0, 228.0, 75.0, 31.0]),
    ("Milho", [41.0, 296.0, 75.0, 32.0]),
    ("Trigo", [52.0, 367.0, 73.0, 29.0]),
    ("2", [379.0, 166.0, 19.0, 25.0]),
    ("7", [391.0, 234.0, 17.0, 25.0]),
    ("4", [407.0, 303.0, 17.0, 23.0]),
];

/// And one that is turned by 5 degrees, so the last words of a row are beside the first of the next.
const TURNED: [Seen; 8] = [
    ("Arroz", [206.0, 257.0, 76.0, 25.0]),
    ("Feijão", [208.0, 325.0, 85.0, 31.0]),
    ("Lentilha", [208.0, 393.0, 110.0, 25.0]),
    ("Milho", [208.0, 461.0, 74.0, 25.0]),
    ("Norte", [920.0, 257.0, 75.0, 25.0]),
    ("Sul", [919.0, 325.0, 44.0, 25.0]),
    ("Leste", [920.0, 393.0, 76.0, 25.0]),
    ("Oeste", [919.0, 460.0, 84.0, 26.0]),
];

fn paper(width: usize, height: usize) -> Picture {
    Picture {
        width,
        height,
        pixels: vec![PAPER; width * height],
    }
}

fn reading(seen: &[Seen], angle: f64) -> Reading {
    let lines = seen.iter().map(|&(text, [left, top, width, height])| {
        let word = Word {
            text: text.to_owned(),
            left,
            top,
            width,
            height,
        };
        (text.to_owned(), vec![word])
    });
    Reading {
        lines: lines.collect(),
        angle,
    }
}

fn place<'a>(lines: &'a [Line], text: &str) -> &'a Line {
    let found = lines.iter().find(|line| line.text.expose() == text);
    found.unwrap()
}

#[test]
fn the_numbers_of_a_straight_picture_are_in_their_rows() {
    let (lines, angle) = reading(&STRAIGHT, 11.0).placed(&paper(1672, 1032));
    assert!(angle.abs() < f64::EPSILON);
    let middle = |text| {
        let line = place(&lines, text);
        line.top + line.height / 2.0
    };
    for (word, number) in [("Arroz", "2"), ("Milho", "7"), ("Trigo", "4")] {
        let apart = middle(word) - middle(number);
        assert!(apart.abs() < 5.0, "{word} {number}: {apart}");
    }
}

#[test]
fn a_picture_that_is_slanted_keeps_its_rows() {
    let (lines, angle) = reading(&TURNED, 5.0).placed(&paper(1672, 1152));
    assert!((angle - 5.0).abs() < f64::EPSILON);
    assert_eq!(lines, reading(&TURNED, 0.0).placed(&paper(1672, 1152)).0);
    let text = text_of(&lines);
    assert!(text.expose().contains("Sul"), "{}", text.expose());
}

/// A line of text has its own words side by side.
#[test]
fn the_lines_of_a_slanted_text_keep_their_places() {
    let word = |text: &str, left: f64, top: f64| Word {
        text: text.to_owned(),
        left,
        top,
        width: 90.0,
        height: 20.0,
    };
    for (is_slanted, drop) in [(true, 0.0), (false, -5.0)] {
        let lines = [100.0, 130.0].map(|top| {
            let words = [0.0, 1.0, 2.0].map(|at| word("uma", 100.0 + at * 100.0, top + at * drop));
            ("uma uma uma".to_owned(), words.to_vec())
        });
        let reading = Reading {
            lines: lines.to_vec(),
            angle: 3.0,
        };
        let (lines, angle) = reading.placed(&paper(600, 300));
        assert_eq!(angle > 0.0, is_slanted);
        assert!(lines[0].height < 22.0, "{}", lines[0].height);
    }
}

#[test]
fn the_words_of_a_straight_picture_are_put_back() {
    let words = reading(&STRAIGHT, 11.0).straight(&paper(1672, 1032));
    let tops: Vec<f64> = words.iter().map(|word| word.top).collect();
    assert!((tops[0] - tops[3]).abs() < 8.0, "{tops:?}");
    // Windows says no angle when it read nothing.
    let same = reading(&STRAIGHT, 0.0).straight(&paper(1672, 1032));
    assert!((same[0].top - 228.0).abs() < f64::EPSILON);
}

/// The letters are where Windows says they are in the picture it put straight.
#[test]
fn a_slanted_picture_is_put_straight() {
    let mut picture = paper(400, 300);
    // A line that goes down to the right, by 10 degrees around the middle.
    let slope = 10_f64.to_radians().tan();
    for x in 60..340 {
        let middle = 150.0 + (x as f64 + 0.5 - 200.0) * slope;
        for y in 0..300 {
            if (y as f64 + 0.5 - middle).abs() < 6.0 {
                picture.pixels[y * 400 + x] = INK;
            }
        }
    }
    // By the left side, and what comes from out of the right one is paper.
    for y in 20..60 {
        picture.pixels[y * 400..y * 400 + 40].fill(INK);
    }
    assert_eq!(picture.clone().put_straight(0.0), picture);
    let straight = picture.put_straight(10.0);
    assert_eq!((straight.width, straight.height), (400, 300));
    for x in [80, 200, 320] {
        assert_eq!(straight.pixels[150 * 400 + x], INK);
        assert_eq!(straight.pixels[140 * 400 + x], PAPER);
        assert_eq!(straight.pixels[160 * 400 + x], PAPER);
    }
    assert_eq!(straight.pixels[2 * 400 + 399], PAPER);
}
