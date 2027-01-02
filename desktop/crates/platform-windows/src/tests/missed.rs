use audie_platform::picture::{Line, text_of};
use audie_user_text::UserText;

use crate::missed::{Packed, Word, packed, with_missed};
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
            words: Vec::new(),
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
    let [word] = number.words.as_slice() else {
        panic!("one word");
    };
    assert_eq!(
        (word.range.clone(), word.left, word.top),
        (0..3, 300.0, 80.0)
    );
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

/// Reads each of these at its place in the picture, in order.
fn read_at(page: &Page, read: &[Line], width: usize, texts: &[&str]) -> Vec<String> {
    let lines = lines_at(page, read, width, texts);
    let order = lines.iter().map(|line| line.text.expose().to_owned());
    order.collect()
}

/// What is read aloud then.
fn text_at(page: &Page, read: &[Line], width: usize, texts: &[&str]) -> String {
    text_of(&lines_at(page, read, width, texts)).into_exposed()
}

fn lines_at(page: &Page, read: &[Line], width: usize, texts: &[&str]) -> Vec<Line> {
    let packed = packed(&page.0, read).unwrap();
    let boxes = boxes(&packed.picture);
    let found: Vec<_> = boxes.iter().filter(|found| found.2 == width).collect();
    assert_eq!(found.len(), texts.len());
    let words: Vec<Word> = (found.iter().zip(texts))
        .map(|(&&(left, top, width), text)| Word {
            text: (*text).to_owned(),
            left: left as f64,
            top: top as f64,
            width: width as f64,
            height: SIZE as f64,
        })
        .collect();
    let mut lines = read.to_vec();
    packed.fill(&mut lines, &words);
    lines
}

/// Rows of cells of two lines, with a number in the middle of their height. Windows reads one column
/// after the other.
fn two_lines(page: &mut Page, number: usize, columns: [usize; 2]) -> Vec<Line> {
    let mut read = Vec::new();
    for (column, left) in columns.into_iter().enumerate() {
        for (row, top) in [(0, 20), (1, 110)] {
            let [first, second] = [
                [["Pintura", "da frente"], ["Duas demãos", "de tinta"]],
                [["Troca", "do piso"], ["Retirada", "do antigo"]],
            ][row][column];
            read.push(page.cell(left, top, 90, first));
            read.push(page.cell(left, top + 24, 80, second));
        }
    }
    for top in [32, 122] {
        page.cell(number, top, 30, "");
    }
    read
}

/// It is at the height of none of the lines, and there is no title to say that it has a column.
#[test]
fn a_number_in_the_middle_of_cells_of_two_lines_is_read_in_its_row() {
    for (number, columns, rows) in [
        (
            300,
            [30, 460],
            "Pintura da frente\t2,0\tDuas demãos de tinta\nTroca do piso\t3,5\tRetirada do antigo",
        ),
        (
            30,
            [200, 460],
            "2,0\tPintura da frente\tDuas demãos de tinta\n3,5\tTroca do piso\tRetirada do antigo",
        ),
        (
            500,
            [30, 250],
            "Pintura da frente\tDuas demãos de tinta\t2,0\nTroca do piso\tRetirada do antigo\t3,5",
        ),
    ] {
        let mut page = Page::new();
        let mut read = two_lines(&mut page, number, columns);
        assert_eq!(text_at(&page, &read, 30, &["2,0", "3,5"]), rows);
        read.push(page.cell(30, 220, 400, "O prazo conta da assinatura."));
        assert_eq!(
            text_at(&page, &read, 30, &["2,0", "3,5"]),
            format!("{rows}\n\nO prazo conta da assinatura.")
        );
    }
}

/// No table, and so it is read in the order of the lines.
#[test]
fn a_number_beside_one_cell_of_two_lines_is_read_before_what_is_below() {
    let mut page = Page::new();
    let read = vec![
        page.cell(30, 20, 90, "Pintura"),
        page.cell(30, 44, 80, "da frente"),
        page.cell(30, 160, 400, "O prazo conta da assinatura."),
    ];
    page.cell(300, 32, 30, "");
    let order = read_at(&page, &read, 30, &["2,0"]);
    assert_eq!(
        order,
        [
            "Pintura",
            "2,0",
            "da frente",
            "O prazo conta da assinatura."
        ]
    );
}

#[test]
fn the_numbers_of_a_list_stay_in_their_column_of_the_page() {
    let mut page = Page::new();
    let mut read = Vec::new();
    for (top, text) in [
        (30, "A equipe apresentou ontem"),
        (60, "os números de cada região"),
        (90, "e a meta do ano que vem."),
    ] {
        read.push(page.cell(30, top, 230, text));
    }
    for (top, text) in [
        (30, "Abrir a planilha do mês"),
        (60, "Conferir os totais de cada loja"),
        (90, "Enviar o resumo para a equipe"),
    ] {
        page.cell(320, top, 12, "");
        read.push(page.cell(360, top, 220, text));
    }
    assert_eq!(
        text_at(&page, &read, 12, &["1", "2", "3"]),
        "A equipe apresentou ontem os números de cada região e a meta do ano que vem.\n\n\
         1\n\nAbrir a planilha do mês\n\n2\n\nConferir os totais de cada loja\n\n3\n\n\
         Enviar o resumo para a equipe"
    );
}

#[test]
fn a_number_stays_beside_one_with_its_unit() {
    let mut page = Page::new();
    let mut read = Vec::new();
    for (top, text) in [(30, "Arroz"), (80, "Trigo"), (130, "Milho")] {
        read.push(page.cell(30, top, 60, text));
        page.cell(330, top, 30, "");
    }
    assert_eq!(
        text_at(&page, &read, 30, &["2", "5", "10 kg"]),
        "Arroz\t2\nTrigo\t5\nMilho\t10 kg"
    );
}

#[test]
fn the_drawings_of_a_menu_under_a_title_with_a_button_are_not_text() {
    let mut page = Page::new();
    let mut read = vec![
        page.cell(30, 30, 200, "Um título por cima"),
        page.cell(560, 30, 21, "X"),
    ];
    for (top, text) in [(80, "Abrir"), (130, "Salvar"), (180, "Sair")] {
        page.fill(30, top, SIZE, SIZE, INK);
        read.push(page.cell(80, top, 90, text));
    }
    let only = ["Um título por cima", "X", "Abrir", "Salvar", "Sair"];
    assert_eq!(read_at(&page, &read, SIZE, &["6", "O", "0"]), only);
}

#[test]
fn the_drawings_before_the_lines_of_a_menu_are_not_text() {
    let mut page = Page::new();
    let mut read = vec![page.cell(30, 30, 200, "Um título por cima")];
    for (top, text) in [(80, "Abrir"), (130, "Salvar"), (180, "Sair")] {
        page.fill(30, top, SIZE, SIZE, INK);
        read.push(page.cell(80, top, 90, text));
    }
    let only = ["Um título por cima", "Abrir", "Salvar", "Sair"];
    assert_eq!(read_at(&page, &read, SIZE, &["6", "O", "0"]), only);
}

#[test]
fn the_first_column_of_a_table_without_its_title_is_read() {
    let mut page = Page::new();
    let mut read = Vec::new();
    for (top, text) in [(30, "Arroz"), (80, "Trigo"), (130, "Milho")] {
        page.cell(30, top, 12, "");
        read.push(page.cell(200, top, 60, text));
        read.push(page.cell(400, top, 50, "Sul"));
    }
    // One of them may still be left out.
    let found = read_at(&page, &read, 12, &["2", "", "5"]);
    assert_eq!(found[..3], ["2", "Arroz", "Sul"]);
    assert_eq!(found[3..], ["Trigo", "Sul", "5", "Milho", "Sul"]);
    // A word is no drawing.
    let found = read_at(&page, &read, 12, &["Não", "Sim", "Sim"]);
    assert_eq!(found[..2], ["Não", "Arroz"]);
}

/// The number begins just under the first line of the cell at its side, in a row that goes down with
/// the letters of another.
#[test]
fn a_number_that_begins_just_out_of_a_row_is_read() {
    for has_second in [true, false] {
        let mut page = Page::new();
        let mut read = vec![
            page.cell(30, 30, 90, "Serviço"),
            page.cell(300, 30, 100, "Prazo"),
            page.cell(460, 30, 90, "Detalhe"),
            page.cell(30, 98, 70, "Pintura"),
            page.cell(460, 98, 90, "Duas demãos"),
        ];
        if has_second {
            read.push(page.cell(30, 130, 70, "da frente"));
            read.push(page.cell(460, 130, 60, "de tinta"));
        }
        page.fill(480, 118, 10, 6, INK);
        page.cell(300, 118, 30, "2,0");
        let found = read_at(&page, &read, 30, &["2,0"]);
        assert!(found.contains(&"2,0".to_owned()), "{found:?}");
    }
}

#[test]
fn two_numbers_with_one_point_between_them_are_both_read() {
    let mut page = Page::new();
    let mut read = vec![
        page.cell(30, 30, 90, "Alimento"),
        page.cell(300, 30, 100, "Fibra"),
    ];
    for (top, text) in [(100, "Arroz"), (121, "Trigo")] {
        read.push(page.cell(30, top, 60, text));
        page.cell(300, top, 30, "2,0");
    }
    let found = read_at(&page, &read, 30, &["2,0", "0,5"]);
    assert_eq!(found[2..], ["Arroz", "2,0", "Trigo", "0,5"]);
}

/// As close as the cells of a table with borders and no room in them.
#[test]
fn what_is_at_the_sides_of_a_border_is_not_one_cell() {
    let mut page = Page::new();
    let mut read = Vec::new();
    for (top, text) in [(30, "Arroz"), (60, "Trigo")] {
        read.push(page.cell(30, top, 60, text));
        page.cell(104, top, 30, "2,0");
        page.cell(141, top, 30, "3,5");
    }
    for left in [97, 137, 178] {
        page.fill(left, 20, 1, 70, 0x0099_9999);
    }
    let found = read_at(&page, &read, 30, &["2,0", "3,5", "0,5", "1,0"]);
    assert_eq!(found, ["Arroz", "2,0", "3,5", "Trigo", "0,5", "1,0"]);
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

/// Beside a cell of two lines there are rows one over the other, and the number is in all of them.
#[test]
fn a_number_beside_a_cell_of_two_lines_is_read_once() {
    let mut page = Page::new();
    let read = vec![
        page.cell(30, 30, 90, "Serviço"),
        page.cell(300, 30, 100, "Prazo"),
        page.cell(460, 30, 90, "Detalhe"),
        page.cell(30, 110, 70, "Pintura"),
        page.cell(460, 98, 90, "Duas demãos"),
        page.cell(460, 122, 60, "de tinta"),
    ];
    page.cell(300, 110, 30, "2,0");
    let packed = packed(&page.0, &read).unwrap();
    // In the row it is in, and not in the one of the first line.
    let boxes = boxes(&packed.picture);
    let number = boxes.iter().find(|found| found.2 == 30).unwrap();
    assert!(
        boxes
            .iter()
            .any(|found| found.2 == 70 && found.1 == number.1),
        "{boxes:?}"
    );
    let lines = all_read(&packed, read, 30, "2,0");
    assert_eq!(
        text_of(&lines).expose(),
        "Serviço\tPrazo\tDetalhe\nPintura\t2,0\tDuas demãos de tinta"
    );
    let number = lines.iter().find(|line| line.text.expose() == "2,0");
    assert_eq!(number.unwrap().top, 110.0);
}

/// As in the middle of two cells of two lines, where no row has the whole number.
#[test]
fn a_number_between_two_rows_is_read_whole() {
    let mut page = Page::new();
    let mut read = vec![page.cell(300, 20, 100, "Prazo")];
    for (top, text) in [(20, "Serviço"), (94, "Pintura"), (126, "da frente")] {
        read.push(page.cell(30, top, 90, text));
        read.push(page.cell(460, top, 90, text));
    }
    // Narrower above, as an "A" is, and no more than that is in the first of the rows.
    page.fill(306, 110, 18, 14, INK);
    page.fill(300, 124, 30, SIZE - 14, INK);
    let packed = packed(&page.0, &read).unwrap();
    let all = boxes(&packed.picture);
    let whole: Vec<_> = all.iter().filter(|found| found.2 == 30).collect();
    let [&(left, top, width)] = whole[..] else {
        panic!("{all:?}")
    };
    let top = top - 14;
    // As high as what is at its side.
    assert!(
        all.iter()
            .any(|found| found.2 == 90 && found.1.abs_diff(top) < SIZE / 4),
        "{all:?}"
    );
    let word = Word {
        text: "2,0".to_owned(),
        left: left as f64,
        top: top as f64,
        width: width as f64,
        height: SIZE as f64,
    };
    let mut lines = read.clone();
    packed.fill(&mut lines, &[word]);
    assert_eq!(lines.len(), read.len() + 1);
    let number = lines.iter().find(|line| line.text.expose() == "2,0");
    let number = number.unwrap();
    // As high as a line of its row.
    assert!([94.0, 126.0].contains(&number.top));
    assert_eq!(number.left, 300.0);
    assert_eq!(
        text_of(&lines).expose(),
        "Serviço\tPrazo\tServiço\nPintura\t2,0\tPintura\nda frente\t\tda frente"
    );
}

/// Reads as `text` each box of this width.
fn all_read(packed: &Packed, mut lines: Vec<Line>, width: usize, text: &str) -> Vec<Line> {
    let boxes = boxes(&packed.picture);
    let words = boxes.iter().filter(|found| found.2 == width);
    let words: Vec<Word> = words
        .map(|&(left, top, width)| Word {
            text: text.to_owned(),
            left: left as f64,
            top: top as f64,
            width: width as f64,
            height: SIZE as f64,
        })
        .collect();
    packed.fill(&mut lines, &words);
    lines
}

/// A table without its first row, and numbers at the right of a column with a short title.
#[test]
fn a_column_of_numbers_where_nothing_was_read_is_read() {
    for has_title in [false, true] {
        let mut page = Page::new();
        let mut read = Vec::new();
        if has_title {
            read.push(page.cell(30, 30, 90, "Alimento"));
            read.push(page.cell(200, 30, 60, "Fibra"));
        }
        for (top, text) in [(80, "Arroz"), (130, "Trigo")] {
            read.push(page.cell(30, top, 60, text));
            page.cell(330, top, 30, "2,0");
        }
        let packed = packed(&page.0, &read).unwrap();
        // With a word after the number too.
        let widths: Vec<usize> = boxes(&packed.picture).iter().map(|found| found.2).collect();
        assert!(widths.ends_with(&[60, 30, 60, 60, 30, 60]), "{widths:?}");
        let lines = all_read(&packed, read, 30, "2,0");
        let order: Vec<&str> = lines.iter().map(|line| line.text.expose()).collect();
        assert!(
            order.ends_with(&["Arroz", "2,0", "Trigo", "2,0"]),
            "{order:?}"
        );
    }
}

#[test]
fn the_drawings_after_the_lines_of_a_menu_are_not_text() {
    let mut page = Page::new();
    let mut read = Vec::new();
    for (top, text) in [(80, "Abrir"), (130, "Salvar"), (180, "Sair")] {
        read.push(page.cell(30, top, 90, text));
        page.fill(300, top, SIZE, SIZE, INK);
    }
    let packed = packed(&page.0, &read).unwrap();
    assert_eq!(all_read(&packed, read.clone(), SIZE, "X"), read);
}

#[test]
fn a_stop_while_looking_for_what_was_missed_leaves_nothing() {
    let mut page = Page::new();
    let read = page.table();
    let stopped = with_missed(&page.0, read.clone(), |_| Ok::<_, &str>(None));
    assert_eq!(stopped, None);
    let failed = with_missed(&page.0, read.clone(), |_| Err("no memory"));
    assert_eq!(failed, Some(read));
}

#[test]
fn a_drawing_higher_than_a_line_is_not_a_cell() {
    let mut page = Page::new();
    let mut read = page.table();
    read.push(page.cell(300, 80, 30, "2,0"));
    read.push(page.cell(300, 130, 32, "0,5"));
    read.push(page.cell(30, 190, 60, "Aveia"));
    page.fill(310, 170, 50, 30, INK);
    page.fill(320, 200, 20, 30, INK);
    assert!(packed(&page.0, &read).is_none());
}

/// Windows straightens a slanted picture, and a line may be given a little over where it is.
#[test]
fn a_line_beside_two_rows_is_read_once() {
    let mut page = Page::new();
    let mut read = vec![
        page.cell(30, 30, 90, "Serviço"),
        page.cell(300, 30, 100, "Detalhe"),
        page.cell(300, 98, 90, "Duas demãos"),
        page.cell(300, 130, 60, "de tinta"),
    ];
    read.push(Line {
        top: 102.0,
        ..page.cell(30, 114, 70, "Pintura")
    });
    assert!(packed(&page.0, &read).is_none());
}

#[test]
fn a_line_that_goes_out_of_the_picture_is_no_trouble() {
    let mut page = Page::new();
    let mut read = page.table();
    read.push(Line {
        height: 60.0,
        ..page.cell(30, 230, 60, "Aveia")
    });
    page.cell(300, 230, 30, "2,0");
    let packed = packed(&page.0, &read).unwrap();
    assert_eq!(
        all_read(&packed, read.clone(), 30, "2,0").len(),
        read.len() + 2
    );
}
