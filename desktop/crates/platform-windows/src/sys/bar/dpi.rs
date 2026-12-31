#![allow(unsafe_code, reason = "calls about the scale of the screen")]

use std::marker::PhantomData;

use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};

/// While this lives, Windows talks to this thread in the pixels of each monitor. Otherwise it would
/// answer in whatever unit the rest of the process asked for.
pub(in crate::sys) struct InPixels {
    before: DPI_AWARENESS_CONTEXT,
    _thread: PhantomData<*const ()>,
}

impl InPixels {
    pub(in crate::sys) fn on_this_thread() -> Self {
        Self {
            before: set(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2),
            _thread: PhantomData,
        }
    }
}

impl Drop for InPixels {
    fn drop(&mut self) {
        set(self.before);
    }
}

fn set(context: DPI_AWARENESS_CONTEXT) -> DPI_AWARENESS_CONTEXT {
    // SAFETY: a value that Windows does not know changes nothing.
    unsafe { SetThreadDpiAwarenessContext(context) }
}
