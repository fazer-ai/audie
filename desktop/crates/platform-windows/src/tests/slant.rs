use audie_platform::picture::{Line, text_of};

use crate::missed::Word;
use crate::picture::{Picture, put_back};
use crate::slant::Reading;

const PAPER: u32 = 0x00FF_FFFF;
const INK: u32 = 0x0011_1111;
const GRAY: u32 = 0x00CC_CCCC;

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

/// With the letters of each word drawn as one line, in a picture that is turned by `slant`. Windows
/// took it as turned by `angle`.
fn drawn(seen: &[Seen], angle: f64, slant: f64, width: usize, height: usize) -> Picture {
    let mut picture = paper(width, height);
    let high = seen.iter().map(|(_, place)| place[3]);
    let high = high.fold(f64::MAX, f64::min);
    let (sin, cos) = slant.to_radians().sin_cos();
    for word in reading(seen, angle).straight(&picture) {
        let middle = (word.left + word.width / 2.0, word.top + word.height / 2.0);
        for (at, pixel) in picture.pixels.iter_mut().enumerate() {
            let x = (at % width) as f64 + 0.5 - middle.0;
            let y = (at / width) as f64 + 0.5 - middle.1;
            let (across, down) = (x * cos + y * sin, y * cos - x * sin);
            if across.abs() < word.width / 2.0 && down.abs() < high / 2.0 {
                *pixel = GRAY;
            }
        }
    }
    picture
}

fn text_at(seen: &[Seen], angle: f64, picture: &Picture) -> String {
    text_of(&reading(seen, angle).placed(picture).0).into_exposed()
}

/// Without its last cell, as many words are beside those of another row as beside those of their own.
#[test]
fn a_slanted_table_with_a_cell_that_was_not_read_keeps_its_rows() {
    let seen = &TURNED[..7];
    let picture = drawn(seen, 5.0, 5.0, 1672, 1152);
    assert_eq!(
        text_at(seen, 5.0, &picture),
        "Arroz\tNorte\nFeijão\tSul\nLentilha\tLeste\nMilho\t"
    );
    // The rows say it too, by how close to the same height their words are.
    let (_, angle) = reading(seen, 5.0).placed(&paper(1672, 1152));
    assert!(angle > 0.0);
    // And here more are beside those of another row.
    let seen = [
        ("Arroz", [37.0, 54.0, 22.0, 14.0]),
        ("Feijão", [36.0, 85.0, 20.0, 12.0]),
        ("Sul", [267.0, 82.0, 22.0, 14.0]),
        ("Lentilha", [37.0, 114.0, 22.0, 14.0]),
        ("Leste", [267.0, 113.0, 22.0, 14.0]),
        ("Oeste", [267.0, 143.0, 18.0, 12.0]),
    ];
    let picture = drawn(&seen, -7.26, -7.26, 414, 214);
    assert_eq!(
        text_at(&seen, -7.26, &picture),
        "Arroz\n\nFeijão\tSul\nLentilha\tLeste\n\tOeste"
    );
}

#[test]
fn a_straight_table_with_cells_that_were_not_read_keeps_its_rows() {
    let seen = [
        ("Arroz", [30.0, 80.0, 58.0, 25.0]),
        ("Feijão", [39.0, 133.0, 67.0, 30.0]),
        ("Sul", [379.0, 81.0, 36.0, 22.0]),
        ("Lentilha", [46.0, 183.0, 85.0, 28.0]),
        ("Leste", [387.0, 131.0, 60.0, 25.0]),
        ("Oeste", [395.0, 184.0, 65.0, 26.0]),
        ("Aveia", [64.0, 293.0, 60.0, 25.0]),
    ];
    let picture = drawn(&seen, 9.17, 0.0, 600, 336);
    assert_eq!(
        text_at(&seen, 9.17, &picture),
        "Arroz\n\nFeijão\tSul\nLentilha\tLeste\n\tOeste\nAveia\t"
    );
}

/// A dash is at the height of no other word, and the words of its row are still beside each other.
#[test]
fn a_straight_table_with_dashes_after_its_words_keeps_its_rows() {
    let seen = [
        ("Arroz", [28.5, 114.1, 56.0, 20.0]),
        ("12", [422.0, 70.5, 24.0, 20.0]),
        ("Milho", [33.5, 153.8, 56.0, 20.0]),
        ("30", [427.0, 110.2, 24.0, 20.0]),
        ("Trigo", [38.5, 193.5, 56.0, 20.0]),
        ("25", [432.0, 149.8, 24.0, 20.0]),
    ];
    let dashes = [
        ("-", [111.3, 117.1, 10.0, 3.0]),
        ("-", [116.3, 156.8, 10.0, 3.0]),
        ("-", [121.3, 196.5, 10.0, 3.0]),
    ];
    let mut read = reading(&seen, 7.2);
    let words = read.lines.iter_mut().step_by(2);
    for ((text, words), (_, dash)) in words.zip(reading(&dashes, 7.2).lines) {
        text.push_str(" -");
        words.extend(dash);
    }
    let (lines, _) = read.placed(&paper(500, 280));
    assert_eq!(
        text_of(&lines).expose(),
        "Arroz -\t12\nMilho -\t30\nTrigo -\t25"
    );
}

/// White letters say as much as black ones, and a word out of the picture says nothing.
#[test]
fn the_letters_say_if_a_picture_is_slanted() {
    let word = [("Lentilha", [150.0, 90.0, 120.0, 20.0])];
    for (slant, is_slanted) in [(6.0, true), (0.0, false)] {
        let mut picture = drawn(&word, 6.0, slant, 400, 200);
        for _ in 0..2 {
            let (_, angle) = reading(&word, 6.0).placed(&picture);
            assert_eq!(angle > 0.0, is_slanted, "{slant}");
            for pixel in &mut picture.pixels {
                *pixel ^= PAPER;
            }
        }
    }
    let out = [("Lentilha", [900.0, 90.0, 120.0, 20.0])];
    let (_, angle) = reading(&out, 6.0).placed(&paper(400, 200));
    assert!(angle.abs() < f64::EPSILON);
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

/// Windows gives a place as tall as the letters of each word.
#[test]
fn each_word_has_a_place_as_tall_as_its_line() {
    let mut read = reading(&[("sem erro", [30.0, 44.0, 30.0, 10.0])], 0.0);
    let (_, words) = &mut read.lines[0];
    words[0].text = "sem".to_owned();
    words.push(Word {
        text: "erro".to_owned(),
        left: 66.0,
        top: 40.0,
        width: 36.0,
        height: 18.0,
    });
    let (lines, _) = read.placed(&paper(200, 100));
    let places = |lines: &[Line]| {
        let words = lines[0].words.iter();
        let places = words.map(|word| (word.range.clone(), word.left, word.top, word.height));
        places.collect::<Vec<_>>()
    };
    assert_eq!(
        places(&lines),
        [(0..3, 30.0, 40.0, 18.0), (4..8, 66.0, 40.0, 18.0)]
    );
    // And there is a margin of 16 around what was read.
    assert_eq!(
        places(&put_back(lines.clone(), 0.0)),
        [(0..3, 14.0, 24.0, 18.0), (4..8, 50.0, 24.0, 18.0)]
    );
    assert!(places(&put_back(lines, 5.0)).is_empty());
}
