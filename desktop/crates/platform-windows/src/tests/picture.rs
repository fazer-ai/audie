use audie_platform::picture::Line;
use audie_user_text::UserText;

use crate::picture::{Picture, Readings};

fn lines(texts: &[&str]) -> Vec<Line> {
    let line = |text: &&str| Line {
        text: UserText::new(*text),
        left: 0.0,
        top: 0.0,
        width: 100.0,
        height: 10.0,
        words: Vec::new(),
    };
    texts.iter().map(line).collect()
}

/// What comes out of the readings, in the order the languages are tried. `None` when the text is in
/// a language Windows does not have.
fn chosen(readings: &[(&str, &[&str])]) -> Option<Vec<String>> {
    let mut all = Readings::default();
    let lines = readings
        .iter()
        .find_map(|(tag, texts)| all.settle(tag, lines(texts)))
        .or_else(|| all.into_doubtful())?;
    Some(
        lines
            .into_iter()
            .map(|line| line.text.into_exposed())
            .collect(),
    )
}

#[test]
fn portuguese_read_with_english_is_not_believed() {
    // As Windows gave it.
    let read = &[
        "Vocé näo tem permissäo para alterar essa opqäo. Peva ao administrador da",
        "organizaqäo que libere o acesso å camera e ao microfone.",
    ];
    assert_eq!(chosen(&[("en-US", read)]), None);
    assert_eq!(chosen(&[("pt-BR", read)]).unwrap(), read);
}

/// As Windows gave them, with English first. Only two words of the table have an accent.
#[test]
fn a_table_with_few_accents_is_read_in_the_other_language_too() {
    let english: &[&str] = &[
        "Alimento",
        "Arroz",
        "Feijäo",
        "Lentilha",
        "Milho",
        "Aveia",
        "Trigo",
        "Cevada",
        "Centeio",
        "Quinoa",
        "Batata",
        "Mandioca",
        "Inhame",
        "Cenoura",
        "Beterraba",
        "Aböbora",
        "Energia",
        "100",
        "107",
        "1 14",
        "121",
        "128",
        "135",
        "142",
        "149",
        "156",
        "163",
        "170",
        "177",
        "184",
        "191",
        "198",
        "Proteina",
        "10,8",
        "11,9",
        "12,10",
        "13,11",
        "14,12",
        "15,13",
        "16,14",
        "Fibra",
        "1,1",
        "0,10",
        "1,11",
        "2,12",
        "3,13",
        "4,14",
    ];
    let portuguese: &[&str] = &["Alimento", "Arroz", "Feijão", "Abóbora", "2,0", "3,1"];
    let both = [("en-US", english), ("pt-BR", portuguese)];
    assert_eq!(chosen(&both).unwrap(), portuguese);
    // With nothing better, it is still most of the table.
    assert_eq!(chosen(&both[..1]).unwrap(), english);
    let word: &[&str] = &["Näo"];
    assert_eq!(
        chosen(&[("en-US", word), ("pt-BR", &["Não"])]).unwrap(),
        ["Não"]
    );
}

#[test]
fn english_with_a_borrowed_word_is_english() {
    let long: &[&str] = &[
        "We met at the café on the corner to go over the plans for next year, and then",
        "walked back to the office in the rain.",
    ];
    let other: &[&str] = &["read again"];
    for (tag, english) in [
        ("en-GB", long),
        ("en-US", &["Meet me at the café"]),
        ("en-US", &[]),
    ] {
        let read = chosen(&[(tag, english), ("pt-BR", other)]);
        assert_eq!(read.unwrap(), english);
    }
    // The other language sees the same letter, so the name has it.
    let name: &[&str] = &["Ask Müller about the new plan"];
    let again: &[&str] = &["Ask Müller about the new pIan"];
    assert_eq!(chosen(&[("en-US", name), ("pt-BR", again)]).unwrap(), name);
}

#[test]
fn a_language_of_another_alphabet_does_not_take_the_place_of_english() {
    let english: &[&str] = &["Ask Müller about the new plan"];
    let russian: &[&str] = &["Азк Миllег аbоut thе nеw рlаn"];
    let read = chosen(&[("en-US", english), ("ru-RU", russian)]);
    assert_eq!(read.unwrap(), english);
    // And it has its own texts, whatever English made of them.
    let text: &[&str] = &["Добрый день"];
    assert_eq!(chosen(&[("ru-RU", text)]).unwrap(), text);
}

#[test]
fn the_margin_goes_all_around_in_the_color_of_the_corner() {
    let picture = Picture {
        width: 2,
        height: 1,
        pixels: vec![7, 9],
    };
    let wide = picture.with_margin();
    assert_eq!((wide.width, wide.height), (34, 33));
    let start = 16 * 34 + 16;
    assert_eq!(&wide.pixels[start - 1..start + 3], [7, 7, 9, 7]);
    assert_eq!(wide.pixels.len(), 34 * 33);
    assert_eq!(wide.pixels.iter().filter(|&&pixel| pixel == 9).count(), 1);
}
