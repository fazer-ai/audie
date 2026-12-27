/// What the disk and the running job say about a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelState {
    /// `resumable` bytes of an earlier download wait on the disk for the next one.
    NotInstalled {
        resumable: u64,
    },
    Downloading(Progress),
    /// Reading files already on this computer to see whether they are the right ones.
    Verifying,
    Installed,
    /// Some file is missing or is not the one of the catalog. Installing again repairs it, and
    /// fetches only what is wrong.
    Damaged,
}

/// Bytes in place, out of the bytes of the whole model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
}
