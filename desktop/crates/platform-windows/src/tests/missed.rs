use audie_platform::picture::{Line, text_of};
use audie_user_text::UserText;

use crate::missed::{Packed, Word, packed};
use crate::picture::Picture;

const PAPER: u32 = 0x00FF_FFFF;
const INK: u32 = 0x0011_1111;
/// A line of text here is this high, and a cell is a box of ink.
const SIZE: usize = 20;

struct Page(Picture);

impl Page {
    fn new() -> Self {
        Self(Picture {
            width: 600,
            height: 260,
            pixels: vec![PAPER; 600 * 260],
        })
    }

    fn fill(&mut self, left: usize, top: usize, width: usize, height: usize, color: u32) {
        let rows = self.0.pixels.chunks_exact_mut(self.0.width);
        for row in rows.skip(top).take(height) {
            row[left..left + width].fill(color);
        }
    }

    /// A cell, with its line when Windows read it.
    fn cell(&mut self, left: usize, top: usize, width: usize, text: &str) -> Line {
        self.fill(left, top, width, SIZE, INK);
        Line {
            text: UserText::new(text),
            left: left as f64,
            top: top as f64,
            width: width as f64,
            height: SIZE as f64,
        }
    }

    /// Three rows, and the lines of what was read: all but the two numbers.
    fn table(&mut self) -> Vec<Line> {
        let read = vec![
            self.cell(30, 30, 90, "Alimento"),
            self.cell(30, 80, 60, "Arroz"),
            self.cell(30, 130, 70, "Trigo"),
            self.cell(300, 30, 100, "Fibra"),
            self.cell(460, 30, 90, "Corredor"),
            self.cell(460, 80, 50, "Sul"),
            self.cell(460, 130, 50, "Norte"),
        ];
        self.cell(300, 80, 30, "2,0");
        self.cell(300, 130, 32, "0,5");
        read
    }
}

/// Where the ink is in what is drawn again: a box for each cell, from the top and from the left.
fn boxes(picture: &Picture) -> Vec<(usize, usize, usize)> {
    let is_ink = |x: usize, y: usize| picture.pixels[y * picture.width + x] == INK;
    let mut found = Vec::new();
    for y in 1..picture.height {
        for x in 1..picture.width {
            if is_ink(x, y) && !is_ink(x - 1, y) && !is_ink(x, y - 1) {
                let end = (x..picture.width).find(|&x| !is_ink(x, y)).unwrap();
                found.push((x, y, end - x));
            }
        }
    }
    found
}

/// Reads each cell of what is drawn again as one of `texts`.
fn filled(packed: &Packed, mut lines: Vec<Line>, texts: &[&str]) -> Vec<Line> {
    let boxes = boxes(&packed.picture);
    assert_eq!(boxes.len(), texts.len());
    let words: Vec<Word> = boxes
        .iter()
        .zip(texts)
        .map(|(&(left, top, width), text)| Word {
            text: (*text).to_owned(),
            left: left as f64,
            top: top as f64,
            width: width as f64,
            height: SIZE as f64,
        })
        .collect();
    packed.fill(&mut lines, &words);
    lines
}

const TABLE: [&str; 9] = [
    "Alimento", "Fibra", "Corredor", "Arroz", "2,0", "Sul", "Trigo", "0,5", "Norte",
];

#[test]
fn a_cell_that_was_missed_goes_back_to_its_place() {
    let mut page = Page::new();
    let read = page.table();
    let packed = packed(&page.0, &read).unwrap();
    // The cells of a row are as far from each other as a line is high.
    let second: Vec<_> = boxes(&packed.picture)[3..6].to_vec();
    assert_eq!(second[1].0 - second[0].0 - second[0].2, SIZE);
    let lines = filled(&packed, read, &TABLE);
    let number = lines.iter().find(|line| line.text.expose() == "2,0");
    let number = number.unwrap();
    assert_eq!((number.left, number.top, number.width), (300.0, 80.0, 30.0));
    let order: Vec<&str> = lines.iter().map(|line| line.text.expose()).collect();
    assert_eq!(order[1..3], ["Arroz", "2,0"]);
    assert_eq!(
        text_of(&lines).expose(),
        "Alimento\tFibra\tCorredor\nArroz\t2,0\tSul\nTrigo\t0,5\tNorte"
    );
}

#[test]
fn the_borders_and_the_colors_of_a_table_are_not_cells() {
    let mut page = Page::new();
    page.fill(10, 65, 560, 50, 0x00DD_DDDD);
    let read = page.table();
    for left in [10, 280, 440, 569] {
        page.fill(left, 15, 1, 150, 0x0099_9999);
    }
    // Close to the letters, as where the rows are low.
    for top in [26, 54, 76, 104, 126, 154] {
        page.fill(10, top, 560, 1, 0x0099_9999);
    }
    let packed = packed(&page.0, &read).unwrap();
    assert!(!packed.picture.pixels.contains(&0x0099_9999));
    let lines = filled(&packed, read, &TABLE);
    assert_eq!(lines.len(), TABLE.len());
}

#[test]
fn nothing_is_drawn_again_when_all_was_read() {
    let mut page = Page::new();
    let mut read = page.table();
    read.push(page.cell(300, 80, 30, "2,0"));
    read.push(page.cell(300, 130, 32, "0,5"));
    assert!(packed(&page.0, &read).is_none());
    assert!(packed(&page.0, &[]).is_none());
}

#[test]
fn the_drawings_before_the_lines_of_a_menu_are_not_text() {
    let mut page = Page::new();
    let mut read = vec![page.cell(30, 30, 200, "Um título por cima")];
    for (top, text) in [(80, "Abrir"), (130, "Salvar"), (180, "Sair")] {
        page.fill(30, top, SIZE, SIZE, INK);
        read.push(page.cell(80, top, 90, text));
    }
    assert!(packed(&page.0, &read).is_none());
}

/// The columns of a page, one a little higher than the other.
#[test]
fn the_lines_of_the_next_column_are_read_once() {
    let mut page = Page::new();
    let mut read = Vec::new();
    for top in [30, 60, 90, 120] {
        read.push(page.cell(30, top + 12, 70, "Uma coluna"));
        read.push(page.cell(200, top, 70, "e a outra"));
    }
    assert!(packed(&page.0, &read).is_none());
}

#[test]
fn what_has_no_letter_or_number_stays_out() {
    let mut page = Page::new();
    let read = page.table();
    let packed = packed(&page.0, &read).unwrap();
    let mut marks = TABLE;
    (marks[4], marks[7]) = ("-", "•");
    assert_eq!(filled(&packed, read.clone(), &marks), read);
}
