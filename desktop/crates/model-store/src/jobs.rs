//! Who is working on each model. A job holds its model until its thread is done with the files,
//! cancelled or not, so two of them never write the same ones.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::{ModelEntry, ModelState, Observer, StoreError};

#[derive(Debug, Default)]
pub(crate) struct Jobs {
    running: Mutex<HashMap<String, Arc<Job>>>,
    released: Condvar,
}

/// One piece of work on one model.
#[derive(Debug, Default)]
pub(crate) struct Job {
    inner: Mutex<Inner>,
    cancelled: Condvar,
}

#[derive(Default)]
struct Inner {
    cancelled: bool,
    phase: Option<ModelState>,
    interrupt: Option<Box<dyn FnOnce() + Send>>,
}

/// Holds the model. Dropping it lets the next job in.
#[derive(Debug)]
pub(crate) struct Claim {
    jobs: Arc<Jobs>,
    id: String,
    job: Arc<Job>,
}

/// A job with the model it is about, and whoever follows it.
pub(crate) struct Task<'a> {
    pub model: &'a ModelEntry,
    pub claim: Claim,
    pub observer: &'a Observer,
}

impl Jobs {
    /// Takes the model. One in use is refused at once, and one whose job was cancelled is waited
    /// for, up to `patience`.
    pub fn claim(self: &Arc<Self>, id: &str, patience: Duration) -> Result<Claim, StoreError> {
        let ending = |running: &mut HashMap<String, Arc<Job>>| {
            running.get(id).is_some_and(|job| job.is_cancelled())
        };
        let (mut running, _) = self
            .released
            .wait_timeout_while(lock(&self.running), patience, ending)
            .unwrap_or_else(PoisonError::into_inner);
        if running.contains_key(id) {
            return Err(StoreError::Busy);
        }
        let job = Arc::new(Job::default());
        running.insert(id.to_owned(), Arc::clone(&job));
        Ok(Claim {
            jobs: Arc::clone(self),
            id: id.to_owned(),
            job,
        })
    }

    /// Asks the job of a model to end. Says whether there was one.
    pub fn cancel(&self, id: &str) -> bool {
        let job = lock(&self.running).get(id).cloned();
        job.as_ref().inspect(|job| job.cancel()).is_some()
    }

    /// What the job of a model is doing. A cancelled one is only ending, and says nothing.
    pub fn phase(&self, id: &str) -> Option<ModelState> {
        let job = lock(&self.running).get(id).cloned()?;
        let inner = lock(&job.inner);
        inner.phase.filter(|_| !inner.cancelled)
    }
}

impl Task<'_> {
    pub fn job(&self) -> &Job {
        &self.claim.job
    }

    pub fn tell(&self, state: ModelState) {
        self.job().set_phase(Some(state));
        (self.observer)(&self.model.id, state);
    }

    /// The last news, `state` being what the disk says from here on.
    pub fn end(self, state: ModelState) {
        self.job().set_phase(None);
        (self.observer)(&self.model.id, state);
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        lock(&self.jobs.running).remove(&self.id);
        self.jobs.released.notify_all();
    }
}

impl Job {
    pub fn is_cancelled(&self) -> bool {
        lock(&self.inner).cancelled
    }

    pub fn check(&self) -> Result<(), StoreError> {
        if self.is_cancelled() {
            return Err(StoreError::Cancelled);
        }
        Ok(())
    }

    /// Waits, unless the job is cancelled first.
    pub fn pause(&self, time: Duration) -> Result<(), StoreError> {
        let (inner, _) = self
            .cancelled
            .wait_timeout_while(lock(&self.inner), time, |inner| !inner.cancelled)
            .unwrap_or_else(PoisonError::into_inner);
        drop(inner);
        self.check()
    }

    /// Runs `interrupt` on cancel, for work that is stuck waiting for something else. It runs at
    /// once when the job was already cancelled.
    pub fn on_cancel(&self, interrupt: impl FnOnce() + Send + 'static) {
        let mut inner = lock(&self.inner);
        if inner.cancelled {
            drop(inner);
            interrupt();
        } else {
            inner.interrupt = Some(Box::new(interrupt));
        }
    }

    fn set_phase(&self, phase: Option<ModelState>) {
        lock(&self.inner).phase = phase;
    }

    fn cancel(&self) {
        let mut inner = lock(&self.inner);
        inner.cancelled = true;
        let interrupt = inner.interrupt.take();
        drop(inner);
        self.cancelled.notify_all();
        if let Some(interrupt) = interrupt {
            interrupt();
        }
    }
}

impl fmt::Debug for Inner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Inner")
            .field("cancelled", &self.cancelled)
            .field("phase", &self.phase)
            .finish_non_exhaustive()
    }
}

/// Nothing here is left half-changed by a panic, so a poisoned lock is still good.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::thread;
    use std::time::Instant;

    use super::*;

    const LONG: Duration = Duration::from_secs(60);

    #[test]
    fn one_job_per_model() {
        let jobs = Arc::new(Jobs::default());
        let held = jobs.claim("a", LONG).unwrap();
        assert!(matches!(jobs.claim("a", LONG), Err(StoreError::Busy)));
        assert!(jobs.claim("b", LONG).is_ok());
        drop(held);
        assert!(jobs.claim("a", LONG).is_ok());
    }

    #[test]
    fn a_cancelled_job_keeps_the_model_until_it_ends() {
        let jobs = Arc::new(Jobs::default());
        let held = jobs.claim("a", LONG).unwrap();
        held.job.set_phase(Some(ModelState::Verifying));
        assert!(jobs.cancel("a"));
        assert_eq!(jobs.phase("a"), None);
        let refused = jobs.claim("a", Duration::ZERO);
        assert!(matches!(refused, Err(StoreError::Busy)));

        let (done, next) = mpsc::channel();
        let waiting = Arc::clone(&jobs);
        thread::spawn(move || done.send(waiting.claim("a", LONG).is_ok()));
        drop(held);
        assert_eq!(next.recv_timeout(LONG), Ok(true));
    }

    #[test]
    fn a_cancel_ends_a_pause() {
        let start = Instant::now();
        // The cancel may win the race to the pause, but not every time.
        for _ in 0..50 {
            let job = Job::default();
            let (tell, about_to) = mpsc::channel();
            thread::scope(|scope| {
                let paused = scope.spawn(|| {
                    tell.send(()).unwrap();
                    job.pause(LONG)
                });
                about_to.recv().unwrap();
                job.cancel();
                let result = paused.join().unwrap();
                assert!(matches!(result, Err(StoreError::Cancelled)));
            });
            assert!(start.elapsed() < LONG, "the pause ran to its end");
        }
    }

    #[test]
    fn a_cancel_runs_the_interrupt_once() {
        let job = Job::default();
        let (tell, told) = mpsc::channel();
        let early = tell.clone();
        job.on_cancel(move || early.send("waiting").unwrap());
        job.cancel();
        job.cancel();
        job.on_cancel(move || tell.send("late").unwrap());
        assert_eq!(told.iter().collect::<Vec<_>>(), ["waiting", "late"]);
    }
}
