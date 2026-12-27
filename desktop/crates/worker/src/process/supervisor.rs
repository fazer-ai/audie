use std::sync::Arc;
use std::time::{Duration, Instant};

use super::worker::Worker;
use super::{Job, Launcher, Message, WorkerError};

/// Where the time comes from. `Arc::new(Instant::now)` outside tests.
pub type Now = Arc<dyn Fn() -> Instant + Send + Sync>;

/// How long the supervisor waits for things that are not a job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// From starting the process to the answer to the opening message. Generous on purpose: loading
    /// a model from a cold disk is slow, not hung.
    pub opening: Duration,
    /// What a cancelled job gets to end by itself, before the process is killed.
    pub cancel_grace: Duration,
    /// How long an idle worker is kept. See [`Supervisor::end_if_idle`].
    pub idle: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            opening: Duration::from_secs(180),
            cancel_grace: Duration::from_millis(500),
            idle: Duration::from_secs(5 * 60),
        }
    }
}

/// Owns at most one worker. It starts when there is something to do, and another one starts after it
/// is lost, always with the same opening message.
pub struct Supervisor {
    launcher: Box<dyn Launcher>,
    limits: Limits,
    now: Now,
    opening: Message,
    worker: Option<Worker>,
    last_used: Instant,
}

impl Supervisor {
    #[must_use]
    pub fn new(launcher: Box<dyn Launcher>, limits: Limits, now: Now, opening: Message) -> Self {
        let last_used = now();
        Self {
            launcher,
            limits,
            now,
            opening,
            worker: None,
            last_used,
        }
    }

    /// Starts a worker if there is none, and returns while it opens.
    pub fn prepare(&mut self) -> Result<(), WorkerError> {
        self.worker().map(|_| ())
    }

    /// The answer of the current worker to the opening message, starting one if there is none.
    ///
    /// Cancelling only stops the wait. If the answer says the worker is of no use, call
    /// [`end`](Self::end).
    pub fn open(&mut self, cancelled: &dyn Fn() -> bool) -> Result<Message, WorkerError> {
        let deadline = self.limits.opening;
        let answer = self.worker()?.open(deadline, cancelled);
        self.last_used = (self.now)();
        answer
    }

    /// Runs one job, and returns its last answer. A lost worker is not replaced here: the next job
    /// starts another, and whether to try this one again is up to the caller.
    pub fn run(&mut self, job: Job<'_>) -> Result<Message, WorkerError> {
        let Limits {
            opening,
            cancel_grace,
            ..
        } = self.limits;
        let worker = self.worker()?;
        let answer = worker
            .open(opening, job.cancelled)
            .and_then(|_| worker.run(job, cancel_grace));
        self.last_used = (self.now)();
        answer
    }

    /// Ends the worker, and changes what the next one opens with.
    pub fn reopen_with(&mut self, opening: Message) {
        self.end();
        self.opening = opening;
    }

    /// Ends the worker. Its memory is back once this returns.
    pub fn end(&mut self) {
        self.worker = None;
    }

    /// Ends the worker if it was not used for [`Limits::idle`], and says whether it did. The owner
    /// calls this from a timer of its own.
    pub fn end_if_idle(&mut self) -> bool {
        let idle = (self.now)().duration_since(self.last_used);
        let end = self.worker.is_some() && idle >= self.limits.idle;
        if end {
            tracing::debug!(?idle, "ending an idle worker");
            self.end();
        }
        end
    }

    fn worker(&mut self) -> Result<&mut Worker, WorkerError> {
        // One that was lost is gone before the next starts: two never hold a model at once.
        let usable = self.worker.take_if(|worker| worker.is_usable());
        self.worker = None;
        let worker = match usable {
            Some(worker) => worker,
            None => {
                self.last_used = (self.now)();
                Worker::new(
                    self.launcher.launch()?,
                    self.launcher.build().to_owned(),
                    Arc::clone(&self.now),
                    &self.opening,
                )?
            }
        };
        Ok(self.worker.insert(worker))
    }
}
