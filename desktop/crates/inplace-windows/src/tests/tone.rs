use audie_inplace::palette::Appearance::{self, Dark, Light};

use super::fake::{APP, Fake};
use crate::host::TextColors;
use crate::locate::locate;
use crate::tone::appearance;

fn seen(colors: Option<(u32, u32)>, window: Option<bool>, system: bool) -> Appearance {
    let fake = Fake::new("um");
    fake.world().colors = colors.map(|(ink, paper)| TextColors { ink, paper });
    fake.world().dark_window = window;
    fake.world().dark_system = system;
    appearance(&fake, &locate(&fake, Some(APP), "um").unwrap())
}

#[test]
fn the_colors_of_the_text_come_first() {
    assert_eq!(seen(Some((0x000000, 0xffffff)), Some(true), true), Light);
    assert_eq!(seen(Some((0xcccccc, 0x0c0c0c)), Some(false), false), Dark);
    // Pure blue is dark and pure green is light: blue is the high byte.
    assert_eq!(seen(Some((0xff0000, 0x00ff00)), None, true), Light);
}

#[test]
fn colors_that_cannot_be_true_are_left_out() {
    // A rich edit with white on white, and WPF with its text on black.
    for colors in [(0xffffff, 0xffffff), (0x000000, 0x000000), (0x202020, 0)] {
        assert_eq!(seen(Some(colors), Some(true), false), Dark);
        assert_eq!(seen(Some(colors), Some(false), true), Light);
    }
}

#[test]
fn then_the_window_then_the_system() {
    assert_eq!(seen(None, Some(true), false), Dark);
    assert_eq!(seen(None, None, true), Dark);
    assert_eq!(seen(None, None, false), Light);
}
