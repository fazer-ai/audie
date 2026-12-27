//! What the threads of the two pipelines have in common.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::Sender;

use audie_speech::SpeechError;

pub(crate) fn send<T>(to: &Sender<T>, job: T) {
    if to.send(job).is_err() {
        tracing::error!("a thread of the pipeline has ended");
    }
}

/// A panic in a job is a failed job. The thread goes on, and the session is not left waiting.
pub(crate) fn guarded<T, E: From<SpeechError>>(job: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
    catch_unwind(AssertUnwindSafe(job)).unwrap_or_else(|_| {
        Err(E::from(SpeechError::Failed {
            detail: "it panicked".to_owned(),
        }))
    })
}
