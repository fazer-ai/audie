//! How much a process may do: its integrity level.
#![allow(unsafe_code, reason = "calls about processes and their tokens")]

use windows::Win32::Foundation::{E_ACCESSDENIED, HANDLE};
use windows::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL,
    TOKEN_QUERY, TokenIntegrityLevel,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::core::{Owned, PWSTR, Result as Returned};

use crate::host::Integrity;

/// The label and the longest identifier Windows makes, aligned for both.
type Label = [u64; 11];

pub(super) fn own_integrity() -> Option<u32> {
    // SAFETY: it takes nothing, and what it gives is always valid and needs no closing.
    let this = unsafe { GetCurrentProcess() };
    level(this).ok()
}

pub(super) fn integrity(process: u32) -> Integrity {
    match open(process).and_then(|process| level(*process)) {
        Ok(level) => Integrity::Level(level),
        Err(error) if error.code() == E_ACCESSDENIED => Integrity::Refused,
        Err(_) => Integrity::Unknown,
    }
}

/// The longest path Windows takes.
const LONGEST_PATH: usize = 32_768;

pub(super) fn program(process: u32) -> Option<String> {
    let process = open(process).ok()?;
    let mut path = vec![0u16; LONGEST_PATH];
    let mut length = LONGEST_PATH as u32;
    // SAFETY: the handle is open, `length` is that of the buffer, and both outlive the call.
    unsafe {
        QueryFullProcessImageNameW(
            *process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &raw mut length,
        )
    }
    .ok()?;
    let path = String::from_utf16_lossy(path.get(..length as usize)?);
    path.rsplit('\\').next().map(ToOwned::to_owned)
}

fn open(process: u32) -> Returned<Owned<HANDLE>> {
    // SAFETY: an identifier with no process behind it is an error.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process) }?;
    // SAFETY: it was opened here and nobody else closes it.
    Ok(unsafe { Owned::new(handle) })
}

fn level(process: HANDLE) -> Returned<u32> {
    let mut token = HANDLE::default();
    // SAFETY: the handle is open, and `token` outlives the call.
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &raw mut token) }?;
    // SAFETY: it was opened here and nobody else closes it.
    let token = unsafe { Owned::new(token) };

    let mut label = Label::default();
    let mut written = 0;
    // SAFETY: the size is that of the buffer, and both outlive the call.
    unsafe {
        GetTokenInformation(
            *token,
            TokenIntegrityLevel,
            Some(label.as_mut_ptr().cast()),
            size_of::<Label>() as u32,
            &raw mut written,
        )
    }?;
    // SAFETY: the call above filled the buffer with this struct, and `Label` is as aligned.
    let sid = unsafe { label.as_ptr().cast::<TOKEN_MANDATORY_LABEL>().read() }
        .Label
        .Sid;
    // SAFETY: the identifier is valid and lives in `label`.
    let parts = unsafe { GetSidSubAuthorityCount(sid) };
    // SAFETY: the count is inside the identifier.
    let last = u32::from(unsafe { parts.read() }).saturating_sub(1);
    // SAFETY: the index is inside the identifier, which always has a part for the level.
    let level = unsafe { GetSidSubAuthority(sid, last) };
    // SAFETY: the part is inside the identifier.
    Ok(unsafe { level.read() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_process_has_a_level_and_it_is_the_same_from_outside() {
        let own = own_integrity().unwrap();
        // From low to system.
        assert!((0x1000..=0x4000).contains(&own), "{own:#x}");
        assert_eq!(integrity(std::process::id()), Integrity::Level(own));
    }

    #[test]
    fn a_process_says_which_program_it_is() {
        let own = std::env::current_exe().unwrap();
        let name = own.file_name().unwrap().to_str().unwrap();
        assert_eq!(program(std::process::id()).as_deref(), Some(name));
        assert_eq!(program(u32::MAX), None);
    }

    #[test]
    fn a_process_that_does_not_exist_is_unknown() {
        // Identifiers are multiples of four.
        assert_eq!(integrity(u32::MAX), Integrity::Unknown);
    }
}
