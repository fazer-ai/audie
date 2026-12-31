use audie_platform::picture::Line;
use audie_user_text::UserText;

use crate::picture::{Picture, is_misread};

fn lines(texts: &[&str]) -> Vec<Line> {
    let line = |text: &&str| Line {
        text: UserText::new(*text),
        left: 0.0,
        top: 0.0,
        width: 100.0,
        height: 10.0,
    };
    texts.iter().map(line).collect()
}

#[test]
fn portuguese_read_with_english_is_not_believed() {
    // As Windows gave it.
    let read = lines(&[
        "Vocé näo tem permissäo para alterar essa opqäo. Peva ao administrador da",
        "organizaqäo que libere o acesso å camera e ao microfone.",
    ]);
    assert!(is_misread("en-US", &read));
    assert!(!is_misread("pt-BR", &read));
}

#[test]
fn english_with_a_borrowed_word_is_english() {
    let read = lines(&[
        "We met at the café on the corner to go over the plans for next year, and then",
        "walked back to the office in the rain.",
    ]);
    assert!(!is_misread("en-GB", &read));
    assert!(!is_misread("en-US", &lines(&["Meet me at the café"])));
    assert!(!is_misread("en-US", &[]));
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
