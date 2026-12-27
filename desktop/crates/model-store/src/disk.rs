use std::io;
use std::path::Path;

/// How much still fits where the models live.
pub trait DiskSpace: Send + Sync {
    /// The bytes this user may still write on the disk of `folder`, which exists.
    fn available(&self, folder: &Path) -> io::Result<u64>;
}

/// The disk of this computer.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemDisk;

impl DiskSpace for SystemDisk {
    fn available(&self, folder: &Path) -> io::Result<u64> {
        fs4::available_space(folder)
    }
}
