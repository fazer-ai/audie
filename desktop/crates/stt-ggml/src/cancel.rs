//! From our [`Cancel`] to the engine's token. Neither lets the other in: the engine only polls a
//! flag of its own, so a thread carries the request over while a run goes on.

use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use audie_speech::Cancel;
use transcribe_cpp::CancelToken;

/// Shorter than anyone notices, long enough to cost nothing.
const POLL: Duration = Duration::from_millis(10);

/// Does `work` while `token` follows `cancel`.
pub(crate) fn follow<T>(cancel: &Cancel, token: &CancelToken, work: impl FnOnce() -> T) -> T {
    thread::scope(|scope| {
        // Dropped when `work` ends, by a panic too, and that ends the thread.
        let (_working, ended) = mpsc::channel::<()>();
        let watcher = thread::Builder::new()
            .name("stt-cancel".into())
            .spawn_scoped(scope, move || {
                while ended.recv_timeout(POLL) == Err(RecvTimeoutError::Timeout) {
                    if cancel.is_cancelled() {
                        token.cancel();
                        return;
                    }
                }
            });
        if let Err(error) = watcher {
            tracing::warn!(%error, "this run can only be cancelled at its end");
        }
        work()
    })
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    #[test]
    fn a_cancel_during_the_work_reaches_the_engine() {
        let (cancel, token) = (Cancel::new(), CancelToken::new());
        follow(&cancel, &token, || {
            assert!(!token.is_cancelled());
            cancel.cancel();
            let asked = Instant::now();
            while !token.is_cancelled() {
                assert!(asked.elapsed() < Duration::from_secs(30), "never arrived");
                thread::yield_now();
            }
        });
    }

    #[test]
    fn work_that_panics_does_not_leave_the_watcher_waiting() {
        let (cancel, token) = (Cancel::new(), CancelToken::new());
        let work = std::panic::catch_unwind(|| follow(&cancel, &token, || panic!("engine")));
        assert!(work.is_err());
        assert!(!token.is_cancelled());
    }
}
