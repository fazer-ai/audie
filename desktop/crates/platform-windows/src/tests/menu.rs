use crate::menu::{is_for_a_key_alone, is_of_the_window};

const KEY_MENU: usize = 0xF100;
const CLOSE: usize = 0xF060;

#[test]
fn alt_alone_opens_no_menu() {
    assert!(is_for_a_key_alone(KEY_MENU, 0));
    assert!(is_for_a_key_alone(KEY_MENU | 0x3, 0));
}

#[test]
fn alt_with_space_opens_the_menu_and_alt_with_f4_closes() {
    assert!(!is_for_a_key_alone(KEY_MENU, ' ' as isize));
    assert!(!is_for_a_key_alone(CLOSE, 0));
}

#[test]
fn only_the_menu_of_the_window_ends_with_it() {
    assert!(is_of_the_window(0x2000_0000));
    assert!(is_of_the_window(0x2000_0003));
    assert!(!is_of_the_window(0x0000_2000));
}
