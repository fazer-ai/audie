use std::sync::Arc;
use std::time::Instant;

/// Where the logic reads the time, so tests can move it by hand.
pub(crate) type Clock = Arc<dyn Fn() -> Instant + Send + Sync>;

pub(crate) fn system_clock() -> Clock {
    Arc::new(Instant::now)
}
