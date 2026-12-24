//! Ending the process on Windows while a voice model is in use.
//!
//! To install an update the updater plugin starts the installer and calls
//! `std::process::exit`, which runs the C++ static destructors of the ONNX
//! Runtime linked into the executable while other threads still run. A model
//! loading (or reading) on one of them then uses destroyed state, the process
//! crashes (0xc0000409) and the installer gives up: the app closes without
//! updating.
//!
//! Exit handlers run in the reverse order of registration, so one registered
//! right before the install runs before those destructors and ends the process
//! there.

/// From now on `std::process::exit` ends the process before any static
/// destructor registered so far. The exit code becomes 0. Does nothing
/// outside Windows, where the app replaces itself without the installer
/// waiting for this process.
pub fn skip_static_destructors() {
    #[cfg(windows)]
    {
        use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};

        extern "C" {
            fn atexit(callback: extern "C" fn()) -> std::ffi::c_int;
        }

        extern "C" fn end_process() {
            // SAFETY: the pseudo handle of this process is always valid.
            let _ = unsafe { TerminateProcess(GetCurrentProcess(), 0) };
        }

        // Every call registers again: a model loaded after an install that
        // failed has destructors newer than the previous registration.
        // SAFETY: `atexit` is the C runtime's, and the callback is a static
        // function that does not unwind.
        if unsafe { atexit(end_process) } != 0 {
            log::warn!("Could not register the exit handler for the update");
        }
    }
}
