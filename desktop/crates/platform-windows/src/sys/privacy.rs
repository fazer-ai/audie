//! The switches of the privacy settings.
#![allow(unsafe_code, reason = "calls to the registry")]

use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW,
};
use windows::core::{HSTRING, w};

use crate::microphone::Switches;

const STORE: &str =
    r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";

pub(crate) fn microphone() -> Switches {
    Switches {
        device: switch(HKEY_LOCAL_MACHINE, STORE),
        desktop_apps: switch(HKEY_CURRENT_USER, &format!(r"{STORE}\NonPackaged")),
        apps: switch(HKEY_CURRENT_USER, STORE),
    }
}

fn switch(root: HKEY, path: &str) -> Option<bool> {
    // "Allow", "Deny" or "Prompt", and the zero.
    let mut value = [0_u16; 16];
    let mut size = size_of_val(&value) as u32;
    // SAFETY: the texts end in zero, the size is that of the buffer, and all of them outlive the
    // call.
    let status = unsafe {
        RegGetValueW(
            root,
            &HSTRING::from(path),
            w!("Value"),
            RRF_RT_REG_SZ,
            None,
            Some(value.as_mut_ptr().cast()),
            Some(&raw mut size),
        )
    };
    status.ok().ok()?;
    let value = String::from_utf16_lossy(&value);
    match value.trim_end_matches('\0') {
        "Allow" => Some(true),
        "Deny" => Some(false),
        _ => None,
    }
}
