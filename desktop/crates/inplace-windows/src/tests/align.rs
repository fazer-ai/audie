use crate::align::align;

/// The text of the app under each word of `read`.
fn words(read: &str, app: &str) -> Option<Vec<String>> {
    let aligned = align(read, app.to_owned())?;
    let mut at = 0;
    Some(
        read.split_inclusive(char::is_whitespace)
            .filter_map(|word| {
                let from = at;
                at += word.encode_utf16().count() as u32;
                let span = aligned.span(from..at)?;
                Some(aligned.app()[span].to_owned())
            })
            .collect(),
    )
}

#[test]
fn spaces_do_not_count() {
    // The copy, then Chromium, Firefox and a terminal.
    let read = "Olá, São Paulo.\r\n\r\nLinha dois.";
    let expected = ["Olá,", "São", "Paulo.", "Linha", "dois."];
    for app in [
        "Olá, São Paulo.\nLinha dois.",
        "Olá, São Paulo.Linha dois.",
        "Olá, São Paulo.          \r\nLinha dois.          \r\n",
        "Olá, São\u{a0}Paulo.\u{fffc}\nLinha dois.",
    ] {
        assert_eq!(words(read, app).unwrap(), expected, "{app:?}");
    }
}

#[test]
fn another_text_is_not_aligned() {
    for app in [
        "um dois",
        "um dois três quatro",
        "um dois quatro",
        "",
        " \n",
    ] {
        assert!(align("um dois três", app.to_owned()).is_none(), "{app:?}");
    }
    assert!(align(" \n", " \n".to_owned()).is_none());
}

#[test]
fn the_markers_of_a_list_may_be_in_the_app_only() {
    let read = "Compras\npão\n10 ovos\n3. leite";
    let app = "Compras\n• pão\n1. 10 ovos\n3. leite";
    assert_eq!(
        words(read, app).unwrap(),
        ["Compras", "pão", "10", "ovos", "3.", "leite"]
    );
    assert!(align("pão\novos", "pão\n+ ovos".to_owned()).is_none());
    assert!(align("ano novo", "2026. ano novo".to_owned()).is_some());
    assert!(align("ano novo", "20260. ano novo".to_owned()).is_none());
}

#[test]
fn offsets_are_utf16_on_one_side_and_bytes_on_the_other() {
    let aligned = align("a 👍🏽 é z", "a  👍🏽 é z".to_owned()).unwrap();
    // The emoji takes four units.
    let at = |range| aligned.app()[aligned.span(range).unwrap()].to_owned();
    assert_eq!(at(2..6), "👍🏽");
    assert_eq!(at(7..8), "é");
    assert_eq!(at(0..10), "a  👍🏽 é z");
    assert_eq!(aligned.span(1..2), None);
    assert_eq!(aligned.span(40..50), None);
}
