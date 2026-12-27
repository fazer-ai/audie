//! Blocks of memory in the form the clipboard takes.
#![allow(unsafe_code, reason = "global memory of Windows")]

use windows::Win32::Foundation::HGLOBAL;
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::core::{Error, Owned, Result as Returned};

pub(super) fn block_of(bytes: &[u8]) -> Returned<Owned<HGLOBAL>> {
    // SAFETY: it takes a size. A block of none would be taken for a promise by the clipboard.
    let block = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) }?;
    // SAFETY: it was made here and nobody else frees it.
    let block = unsafe { Owned::new(block) };
    let locked = Locked::new(*block).ok_or_else(Error::from_thread)?;
    // SAFETY: the block has at least this size, is not in use by anybody else, and is new, so it
    // does not overlap the bytes.
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), locked.start, bytes.len()) };
    drop(locked);
    Ok(block)
}

/// # Safety
///
/// `block` is a global block that stays alive and unchanged during the call, as the ones of an open
/// clipboard do.
pub(super) unsafe fn bytes_of(block: HGLOBAL) -> Option<Vec<u8>> {
    // SAFETY: the block is alive.
    let size = unsafe { GlobalSize(block) };
    let locked = Locked::new(block)?;
    // SAFETY: it is locked at this address, has this size, and nobody writes to it.
    Some(unsafe { std::slice::from_raw_parts(locked.start, size) }.to_vec())
}

/// A block kept in one place while this lives.
struct Locked {
    block: HGLOBAL,
    start: *mut u8,
}

impl Locked {
    fn new(block: HGLOBAL) -> Option<Self> {
        // SAFETY: a block that is not valid gives null, and `drop` unlocks it.
        let start = unsafe { GlobalLock(block) }.cast::<u8>();
        (!start.is_null()).then_some(Self { block, start })
    }
}

impl Drop for Locked {
    fn drop(&mut self) {
        // The error only says that nobody else has it locked.
        // SAFETY: it pairs with the lock in `new`.
        drop(unsafe { GlobalUnlock(self.block) });
    }
}
