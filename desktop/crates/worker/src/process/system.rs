//! The two things the standard library cannot do for the child process.
#![allow(
    unsafe_code,
    reason = "taking file descriptor 1 from native code and leaving without exit handlers are calls to the C library"
)]

use std::fs::File;
use std::io;

/// Takes stdout for the protocol, and sends whatever else is written to it to stderr.
///
/// Native code prints to stdout in places, and one stray byte there breaks the protocol.
pub(super) fn claim_stdout() -> io::Result<File> {
    #[cfg(unix)]
    let own = {
        use std::os::fd::AsFd;
        io::stdout().as_fd().try_clone_to_owned()?
    };
    #[cfg(windows)]
    let own = {
        use std::os::windows::io::AsHandle;
        io::stdout().as_handle().try_clone_to_owned()?
    };
    // SAFETY: both numbers are the standard descriptors, open since the process started, and the
    // call takes no pointer.
    if unsafe { libc::dup2(2, 1) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(File::from(own))
}

/// Leaves now. The exit handlers of a library may fail or wait for a GPU that hangs, and the system
/// takes everything back anyway.
pub(super) fn leave(code: i32) -> ! {
    // SAFETY: it ends the process, so there is nothing after it to be left in a bad state.
    unsafe { libc::_exit(code) }
}
