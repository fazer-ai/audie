#![allow(unsafe_code, reason = "a call to the shell")]

use std::thread;
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::BOOL;

use audie_platform::PlatformError;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::w;

use super::com::Apartment;

/// What the shell answers up to here is an error.
const LAST_ERROR: usize = 32;

/// On a thread of its own, because the shell asks for a kind of COM the caller may not have.
pub(crate) fn open_microphone() -> Result<(), PlatformError> {
    let answer = thread::spawn(open).join().unwrap_or_default();
    if answer > LAST_ERROR {
        Ok(())
    } else {
        Err(PlatformError::Failed {
            detail: format!("the settings did not open: {answer}"),
        })
    }
}

fn open() -> usize {
    let _apartment = Apartment::single_threaded();
    // SAFETY: the texts are constants that end in zero, and the rest may be null.
    let instance = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            w!("ms-settings:privacy-microphone"),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    instance.0 as usize
}

/// The person asked the system for less movement. Unknown is no.
pub(crate) fn reduced_motion() -> bool {
    let mut animates = BOOL(1);
    // SAFETY: this question writes a BOOL, and the pointer is to one that outlives the call.
    let asked = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut animates).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    asked.is_ok() && !animates.as_bool()
}
