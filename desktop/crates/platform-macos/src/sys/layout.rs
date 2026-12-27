//! Which key gives a letter in the layout in use.
#![allow(unsafe_code, reason = "no maintained crate has these Carbon functions")]

use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::mpsc;
use std::time::Duration;

use dispatch2::DispatchQueue;
use objc2::MainThreadMarker;
use objc2_core_foundation::{CFData, CFRetained, CFString, CFType};

const KEYS: u16 = 128;
const ACTION_DISPLAY: u16 = 3;
const NO_DEAD_KEYS: u32 = 1;
/// Asked with Command held, because layouts change under it: "Dvorak, QWERTY with Command" is one,
/// and layouts with no Latin letters are others.
const WITH_COMMAND: u32 = 1;

/// A main thread that is busy, or that runs no loop, must not hold the shortcut.
const MAIN_THREAD_TIMEOUT: Duration = Duration::from_millis(200);

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    static kTISPropertyUnicodeKeyLayoutData: Option<&'static CFString>;
    fn TISCopyCurrentKeyboardLayoutInputSource() -> Option<NonNull<CFType>>;
    fn TISGetInputSourceProperty(source: &CFType, key: &CFString) -> *const c_void;
    safe fn LMGetKbdType() -> u8;
    fn UCKeyTranslate(
        layout: *const u8,
        key: u16,
        action: u16,
        modifiers: u32,
        keyboard: u32,
        options: u32,
        dead_keys: *mut u32,
        capacity: usize,
        length: *mut usize,
        text: *mut u16,
    ) -> i32;
}

/// `None` when macOS does not say. The caller then has the key of the usual layout.
pub(super) fn key_for(letter: char) -> Option<u16> {
    // The layout may only be read from the main thread: elsewhere macOS ends the process.
    if let Some(main) = MainThreadMarker::new() {
        return find(letter, main);
    }
    let (answer, answered) = mpsc::channel();
    DispatchQueue::main().exec_async(move || {
        let key = MainThreadMarker::new().and_then(|main| find(letter, main));
        if answer.send(key).is_err() {
            tracing::debug!("the keyboard layout came too late");
        }
    });
    answered.recv_timeout(MAIN_THREAD_TIMEOUT).ok().flatten()
}

fn find(letter: char, main: MainThreadMarker) -> Option<u16> {
    let layout = current(main)?;
    (0..KEYS).find(|key| character(&layout, *key) == Some(letter))
}

fn current(_: MainThreadMarker) -> Option<CFRetained<CFData>> {
    // SAFETY: this is the main thread, as the call wants.
    let source = unsafe { TISCopyCurrentKeyboardLayoutInputSource() }?;
    // SAFETY: a call named Copy hands over a reference, taken here once.
    let source = unsafe { CFRetained::from_raw(source) };
    // SAFETY: a constant of the framework, set before any code of ours runs.
    let key = unsafe { kTISPropertyUnicodeKeyLayoutData }?;
    // SAFETY: the source is alive, and the key is one it takes.
    let data = unsafe { TISGetInputSourceProperty(&source, key) };
    let data = NonNull::new(data.cast::<CFData>().cast_mut())?;
    // SAFETY: this property is a CFData. The source owns it, so it is retained to outlive it.
    Some(unsafe { CFRetained::retain(data) })
}

fn character(layout: &CFData, key: u16) -> Option<char> {
    let mut dead_keys = 0;
    let mut length = 0;
    let mut text = [0_u16; 4];
    // SAFETY: the bytes are a keyboard layout that macOS gave, alive for the call. The pointers are
    // to live locals, and the capacity is the size of the buffer.
    let status = unsafe {
        UCKeyTranslate(
            layout.byte_ptr(),
            key,
            ACTION_DISPLAY,
            WITH_COMMAND,
            u32::from(LMGetKbdType()),
            NO_DEAD_KEYS,
            &raw mut dead_keys,
            text.len(),
            &raw mut length,
            text.as_mut_ptr(),
        )
    };
    match (status, length) {
        (0, 1) => char::from_u32(u32::from(text[0])),
        _ => None,
    }
}
