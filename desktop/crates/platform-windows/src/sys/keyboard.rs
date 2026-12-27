#![allow(unsafe_code, reason = "calls to the keyboard")]

use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, MapVirtualKeyW, SendInput,
    VIRTUAL_KEY, VK_INSERT,
};

use crate::host::{NotPosted, Stroke};
use crate::keys::{
    LEFT_ALT, LEFT_CONTROL, LEFT_SHIFT, LEFT_WIN, RIGHT_ALT, RIGHT_CONTROL, RIGHT_SHIFT, RIGHT_WIN,
};

const MODIFIERS: [u16; 8] = [
    LEFT_SHIFT,
    RIGHT_SHIFT,
    LEFT_CONTROL,
    RIGHT_CONTROL,
    LEFT_ALT,
    RIGHT_ALT,
    LEFT_WIN,
    RIGHT_WIN,
];

pub(super) fn modifiers_held() -> Vec<u16> {
    MODIFIERS
        .into_iter()
        // SAFETY: it takes the number of a key. The sign says that the key is down.
        .filter(|&key| unsafe { GetAsyncKeyState(key.into()) } < 0)
        .collect()
}

pub(super) fn post(strokes: &[Stroke]) -> Result<(), NotPosted> {
    let inputs: Vec<INPUT> = strokes.iter().map(input).collect();
    // SAFETY: the count goes with the slice, and the size is that of one of them.
    let taken = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
    if usize::try_from(taken) == Ok(inputs.len()) {
        Ok(())
    } else {
        Err(NotPosted)
    }
}

fn input(stroke: &Stroke) -> INPUT {
    let mut flags = KEYBD_EVENT_FLAGS::default();
    if !stroke.down {
        flags |= KEYEVENTF_KEYUP;
    }
    if is_extended(stroke.key) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    // Remote desktops and games look at the place of the key, not at its name.
    // SAFETY: it takes two numbers and gives another.
    let place = unsafe { MapVirtualKeyW(stroke.key.into(), MAPVK_VK_TO_VSC) };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(stroke.key),
                wScan: u16::try_from(place).unwrap_or_default(),
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// The keys that share their place with one of the number pad or of the left side.
fn is_extended(key: u16) -> bool {
    [VK_INSERT.0, RIGHT_CONTROL, RIGHT_ALT, LEFT_WIN, RIGHT_WIN].contains(&key)
}
