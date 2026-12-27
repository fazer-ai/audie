//! The shortcuts of copy and paste, pressed as a person would.

use std::time::Duration;

use audie_platform::PlatformError;

use crate::host::{Clock, Keyboard, NotPosted, Stroke};

const ENTER: u16 = 0x0D;
const SHIFT: u16 = 0x10;
const CONTROL: u16 = 0x11;
pub(crate) const INSERT: u16 = 0x2D;
pub(crate) const C: u16 = 0x43;
pub(crate) const V: u16 = 0x56;
pub(crate) const LEFT_WIN: u16 = 0x5B;
pub(crate) const RIGHT_WIN: u16 = 0x5C;
pub(crate) const LEFT_SHIFT: u16 = 0xA0;
pub(crate) const RIGHT_SHIFT: u16 = 0xA1;
pub(crate) const LEFT_CONTROL: u16 = 0xA2;
pub(crate) const RIGHT_CONTROL: u16 = 0xA3;
pub(crate) const LEFT_ALT: u16 = 0xA4;
pub(crate) const RIGHT_ALT: u16 = 0xA5;

/// No keyboard has it and no app answers to it.
const NO_KEY: u16 = 0xE8;

/// For apps that look at the keyboard instead of at the event.
const HOLD: Duration = Duration::from_millis(50);

const RELEASE_TIMEOUT: Duration = Duration::from_secs(1);
const RELEASE_POLL: Duration = Duration::from_millis(10);

/// The letters go by the name of the key, which follows the layout, so they are right in any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shortcut {
    Copy,
    /// Ctrl+Insert: copies, and in a terminal with nothing selected it does not stop the program.
    CopyNearTerminal,
    Paste,
    /// Shift+Insert: every terminal pastes with it, and not all of them with Ctrl+V.
    PasteInTerminal,
    Enter,
    ControlEnter,
}

impl Shortcut {
    fn keys(self) -> (Option<u16>, u16) {
        match self {
            Self::Copy => (Some(CONTROL), C),
            Self::CopyNearTerminal => (Some(CONTROL), INSERT),
            Self::Paste => (Some(CONTROL), V),
            Self::PasteInTerminal => (Some(SHIFT), INSERT),
            Self::Enter => (None, ENTER),
            Self::ControlEnter => (Some(CONTROL), ENTER),
        }
    }
}

/// Waits until the keys of the shortcut that started this are up. The ones that stay down are let go
/// by [`press`], but only the person can say when the finger is off.
pub(crate) fn wait_for_release(host: &(impl Keyboard + Clock)) {
    let deadline = host.now() + RELEASE_TIMEOUT;
    while !host.modifiers_held().is_empty() && host.now() < deadline {
        host.sleep(RELEASE_POLL);
    }
}

pub(crate) fn press(
    host: &(impl Keyboard + Clock),
    shortcut: Shortcut,
) -> Result<(), PlatformError> {
    let (modifier, key) = shortcut.keys();
    let mut strokes = let_go(&host.modifiers_held(), modifier);
    strokes.extend(modifier.map(down));
    strokes.extend([down(key), up(key)]);
    let pressed = host.post(&strokes);
    host.sleep(HOLD);
    // Also after a failure: Ctrl left down would turn everything typed next into shortcuts. And also
    // when the person holds it: whether they still do cannot be known at the moment it goes up.
    let released = modifier.map_or(Ok(()), |modifier| host.post(&[up(modifier)]));
    pressed
        .and(released)
        .map_err(|NotPosted| PlatformError::Failed {
            detail: "the system did not take the keys".to_owned(),
        })
}

/// Releases what would make it another shortcut. Alt or the Windows key going up alone opens a menu,
/// so another key goes in between.
fn let_go(held: &[u16], modifier: Option<u16>) -> Vec<Stroke> {
    let sides = match modifier {
        Some(SHIFT) => &[LEFT_SHIFT, RIGHT_SHIFT][..],
        Some(_) => &[LEFT_CONTROL, RIGHT_CONTROL],
        None => &[],
    };
    let mut strokes: Vec<Stroke> = held
        .iter()
        .filter(|key| !sides.contains(key))
        .map(|&key| up(key))
        .collect();
    if !strokes.is_empty() {
        strokes.splice(0..0, [down(NO_KEY), up(NO_KEY)]);
    }
    strokes
}

const fn down(key: u16) -> Stroke {
    Stroke { key, down: true }
}

const fn up(key: u16) -> Stroke {
    Stroke { key, down: false }
}
