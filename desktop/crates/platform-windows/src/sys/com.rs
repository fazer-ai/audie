//! COM on this thread.
#![allow(unsafe_code, reason = "calls to COM")]

use std::marker::PhantomData;

use windows::Win32::System::Com::{
    COINIT, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, COINIT_MULTITHREADED, CoInitializeEx,
    CoUninitialize,
};

/// COM is on for this thread while this lives.
pub(super) struct Apartment {
    entered: bool,
    /// It belongs to the thread that made it.
    _thread: PhantomData<*const ()>,
}

impl Apartment {
    pub(super) fn multithreaded() -> Self {
        Self::enter(COINIT_MULTITHREADED)
    }

    /// The kind the shell asks for.
    pub(super) fn single_threaded() -> Self {
        Self::enter(COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE)
    }

    fn enter(kind: COINIT) -> Self {
        // SAFETY: there is no reserved argument, and `drop` undoes it on the same thread.
        let entered = unsafe { CoInitializeEx(None, kind) };
        Self {
            // It fails when the thread already has COM in the other kind, which works as well.
            entered: entered.is_ok(),
            _thread: PhantomData,
        }
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.entered {
            // SAFETY: it pairs with the call in `enter` that worked, on this same thread.
            unsafe { CoUninitialize() };
        }
    }
}
