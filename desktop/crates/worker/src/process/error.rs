use std::time::Duration;

/// Why a worker did not answer. None of these holds what was sent to it.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WorkerError {
    #[error("the worker did not start: {detail}")]
    NotStarted { detail: String },
    /// The executable was replaced while the app was running. Only restarting the app helps.
    #[error("the worker is build {found} and the app is build {expected}")]
    WrongBuild { expected: String, found: String },
    #[error("the worker ended: {detail}")]
    Crashed { detail: String },
    #[error("the worker did not answer in {after:?}")]
    Hung { after: Duration },
    #[error("the worker sent something else: {detail}")]
    Garbled { detail: String },
    #[error("the message does not fit: {detail}")]
    Unsendable { detail: String },
    #[error("the job was cancelled")]
    Cancelled,
}

impl WorkerError {
    /// Whether the job may be what took the worker down.
    #[must_use]
    pub fn lost_worker(&self) -> bool {
        matches!(
            self,
            Self::Crashed { .. } | Self::Hung { .. } | Self::Garbled { .. }
        )
    }
}
