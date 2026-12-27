use audie_user_text::UserText;

use crate::formats::{Offer, from_text, to_save, to_text};

fn system(format: u32) -> Offer {
    Offer { format, name: None }
}

fn named(format: u32, name: &str) -> Offer {
    Offer {
        format,
        name: Some(name.to_owned()),
    }
}

#[test]
fn text_is_saved_once_with_what_the_app_registered() {
    // As Word offers it: Unicode, its own formats, and then what Windows makes.
    let offers = [
        named(0xC00E, "DataObject"),
        system(13),
        named(0xC0A1, "HTML Format"),
        named(0xC0A2, "ai.fazer.audie.write"),
        system(16),
        system(1),
        system(7),
    ];
    assert_eq!(to_save(&offers), [13, 0xC0A1, 16]);
}

#[test]
fn of_the_forms_of_a_picture_the_one_the_app_wrote_is_saved() {
    let first_is_v5 = [system(17), system(2), system(8)];
    assert_eq!(to_save(&first_is_v5), [17]);
    let first_is_dib = [system(8), system(2), system(17)];
    assert_eq!(to_save(&first_is_dib), [8]);
    let first_is_bitmap = [system(2), system(8), system(17)];
    assert_eq!(to_save(&first_is_bitmap), [8]);
}

#[test]
fn a_metafile_is_saved_in_the_form_that_has_no_handle_inside() {
    assert_eq!(to_save(&[system(3), system(14)]), [14]);
}

#[test]
fn files_go_back() {
    let offers = [system(15), named(0xC200, "Preferred DropEffect")];
    assert_eq!(to_save(&offers), [15, 0xC200]);
}

#[test]
fn what_only_its_app_can_read_is_left() {
    // A palette, the ones an app draws itself, private ones and other drawing handles.
    let private = [9, 0x80, 0x81, 0x82, 0x83, 0x8E, 0x200, 0x2FF, 0x300, 0x3FF];
    assert!(to_save(&private.map(system)).is_empty());
}

#[test]
fn text_goes_and_comes_with_the_line_ends_of_each_side() {
    let contents = from_text(&UserText::new("maçã 🍎\num\r\ndois\0 "));
    let [(13, bytes)] = contents.0.as_slice() else {
        panic!("{contents:?}")
    };
    let units: Vec<u16> = bytes
        .chunks(2)
        .map(|pair| u16::from_ne_bytes([pair[0], pair[1]]))
        .collect();
    assert_eq!(
        String::from_utf16(&units).unwrap(),
        "maçã 🍎\r\num\r\ndois \0"
    );
    assert_eq!(to_text(bytes).expose(), "maçã 🍎\num\ndois ");
}

#[test]
fn what_comes_after_the_end_of_the_text_is_not_text() {
    let bytes: Vec<u8> = "oi\0lixo"
        .encode_utf16()
        .flat_map(u16::to_ne_bytes)
        .collect();
    assert_eq!(to_text(&bytes).expose(), "oi");
    assert_eq!(to_text(&bytes[..3]).expose(), "o");
}
