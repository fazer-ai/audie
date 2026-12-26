use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Asks for a job to end. The engine looks at it between steps, and answers with
/// [`SpeechError::Cancelled`](crate::SpeechError::Cancelled).
#[derive(Debug, Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}
