//! What Windows does only for a program that came in a package, such as the one of the Microsoft Store.
#![allow(unsafe_code, reason = "a call that writes a text")]

use windows::ApplicationModel::{StartupTask, StartupTaskState};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::Storage::Packaging::Appx::{
    GetCurrentPackageFamilyName, PACKAGE_FAMILY_NAME_MAX_LENGTH,
};
use windows::core::{PWSTR, Result, h};

use crate::startup::Startup;

/// The name of the package this program runs from. None outside of one.
pub(crate) fn family() -> Option<String> {
    let mut name = [0_u16; PACKAGE_FAMILY_NAME_MAX_LENGTH as usize + 1];
    let mut length = name.len() as u32;
    // SAFETY: the length is that of the buffer, and both outlive the call.
    let answer =
        unsafe { GetCurrentPackageFamilyName(&raw mut length, Some(PWSTR(name.as_mut_ptr()))) };
    if answer != ERROR_SUCCESS {
        return None;
    }
    // The length counts the zero at the end.
    let name = name.get(..(length as usize).checked_sub(1)?)?;
    Some(String::from_utf16_lossy(name))
}

pub(crate) fn startup() -> Result<Startup> {
    Ok(read(task()?.State()?))
}

pub(crate) fn set_startup(on: bool) -> Result<Startup> {
    let task = task()?;
    if on {
        return Ok(read(task.RequestEnableAsync()?.join()?));
    }
    task.Disable()?;
    Ok(read(task.State()?))
}

/// The one of `desktop/packaging/windows/store/AppxManifest.xml`.
fn task() -> Result<StartupTask> {
    StartupTask::GetAsync(h!("audieLogin"))?.join()
}

fn read(state: StartupTaskState) -> Startup {
    match state {
        StartupTaskState::Enabled | StartupTaskState::EnabledByPolicy => Startup::On,
        StartupTaskState::Disabled => Startup::Off,
        _ => Startup::OffInWindows,
    }
}
