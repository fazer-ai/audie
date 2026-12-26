use std::io;

/// Why a model was not installed, checked or removed.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("the catalog has no model {id}")]
    UnknownModel { id: String },
    /// Another job holds the model, or one that was cancelled is still ending.
    #[error("another job is using the model")]
    Busy,
    #[error("the job was cancelled")]
    Cancelled,
    #[error("the model is not installed")]
    NotInstalled,
    #[error("the disk needs {needed} bytes and has {available}")]
    NotEnoughSpace { needed: u64, available: u64 },
    /// The connection stayed open and sent nothing for too long.
    #[error("the connection stopped sending")]
    Stalled,
    #[error("the connection failed: {detail}")]
    Connection { detail: String },
    #[error("the server answered {status}")]
    Refused { status: u16 },
    /// What came is not the file of the catalog. A network that asks for a login answers like this.
    #[error("the server sent something that is not {file}")]
    WrongContent { file: String },
    #[error("the disk failed: {0}")]
    Disk(#[from] io::Error),
}

impl StoreError {
    /// The stable code the UI looks the sentence up by.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::UnknownModel { .. } => "unknown_model",
            Self::Busy => "model_busy",
            Self::Cancelled => "download_cancelled",
            Self::NotInstalled => "model_missing",
            Self::NotEnoughSpace { .. } => "disk_full",
            Self::Disk(error) if error.kind() == io::ErrorKind::StorageFull => "disk_full",
            Self::Stalled => "download_stalled",
            Self::Connection { .. } => "download_connection",
            Self::Refused { .. } => "download_refused",
            Self::WrongContent { .. } => "download_wrong_content",
            Self::Disk(_) => "disk_failed",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_disk_that_fills_midway_reads_as_full() {
        let full = StoreError::from(io::Error::from(io::ErrorKind::StorageFull));
        assert_eq!(full.code(), "disk_full");
        let other = StoreError::from(io::Error::from(io::ErrorKind::PermissionDenied));
        assert_eq!(other.code(), "disk_failed");
    }
}
