use std::ops::ControlFlow;
use std::time::Duration;

use super::supervisor::Now;
use super::{FromWorker, Link, Message, Received, ToWorker, WorkerError};

/// How often a running job looks at whether it was cancelled.
const CANCEL_POLL: Duration = Duration::from_millis(20);

/// The opening message is the first job, so the numbers of the others start after it.
const OPENING: u64 = 0;

/// One thing for the worker to do.
pub struct Job<'a> {
    pub message: &'a Message,
    /// How long the worker may take. Only the time spent waiting for it counts, not the time
    /// `on_part` holds an answer.
    pub deadline: Duration,
    /// Looked at while waiting for the worker, and not during `on_part`.
    pub cancelled: &'a dyn Fn() -> bool,
    /// Takes the answers before the last one. `Break` cancels the job.
    pub on_part: &'a mut dyn FnMut(Message) -> ControlFlow<()>,
}

/// The conversation with one running process, one job at a time.
pub(super) struct Worker {
    link: Box<dyn Link>,
    now: Now,
    build: String,
    greeted: bool,
    /// The answer to the opening message, once it came.
    opened: Option<Message>,
    last_id: u64,
    lost: bool,
}

/// How waiting for a job ended with the worker still fine.
enum Waited {
    End(Message),
    /// The caller does not want the rest.
    Stopped,
}

impl Worker {
    /// Sends the opening message and does not wait for the answer.
    pub(super) fn new(
        mut link: Box<dyn Link>,
        build: String,
        now: Now,
        opening: &Message,
    ) -> Result<Self, WorkerError> {
        link.send(&job(OPENING, opening), &opening.body)?;
        Ok(Self {
            link,
            now,
            build,
            greeted: false,
            opened: None,
            last_id: OPENING,
            lost: false,
        })
    }

    /// The answer to the opening message. A cancel here only stops the wait: the worker goes on
    /// opening, and the next call finds it further along.
    pub(super) fn open(
        &mut self,
        deadline: Duration,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Message, WorkerError> {
        if let Some(answer) = &self.opened {
            return Ok(answer.clone());
        }
        let ignore = &mut |_| ControlFlow::Continue(());
        match self.wait(OPENING, deadline, cancelled, ignore)? {
            Waited::End(answer) => {
                self.opened = Some(answer.clone());
                Ok(answer)
            }
            Waited::Stopped => Err(WorkerError::Cancelled),
        }
    }

    /// Runs a job in an open worker. A cancelled job gets `grace` to end before the worker is killed.
    pub(super) fn run(&mut self, work: Job<'_>, grace: Duration) -> Result<Message, WorkerError> {
        if (work.cancelled)() {
            return Err(WorkerError::Cancelled);
        }
        self.last_id += 1;
        let id = self.last_id;
        self.link.send(&job(id, work.message), &work.message.body)?;
        match self.wait(id, work.deadline, work.cancelled, work.on_part)? {
            Waited::End(answer) => Ok(answer),
            Waited::Stopped => {
                self.cancel(id, grace);
                Err(WorkerError::Cancelled)
            }
        }
    }

    /// Whether another job can go to this process. One that is still opening counts.
    pub(super) fn is_usable(&mut self) -> bool {
        if self.lost {
            return false;
        }
        // It may have ended since the last job, and it has nothing to say between two.
        self.opened.is_none() || matches!(self.link.receive(Duration::ZERO), Received::Nothing)
    }

    fn cancel(&mut self, id: u64, grace: Duration) {
        let ignore = &mut |_| ControlFlow::Continue(());
        let ended = self
            .link
            .send(&ToWorker::Cancel { id }, &[])
            .and_then(|()| self.wait(id, grace, &|| false, ignore));
        if let Err(error) = ended {
            tracing::warn!(%error, "a cancelled job did not stop, so its worker was killed");
        }
    }

    /// Hands over the parts of job `id` until its end.
    fn wait(
        &mut self,
        id: u64,
        deadline: Duration,
        cancelled: &dyn Fn() -> bool,
        on_part: &mut dyn FnMut(Message) -> ControlFlow<()>,
    ) -> Result<Waited, WorkerError> {
        let mut left = deadline;
        loop {
            if cancelled() {
                return Ok(Waited::Stopped);
            }
            let step = left.min(CANCEL_POLL);
            let before = (self.now)();
            let received = self.link.receive(step);
            // Never more than was asked for: on Windows the clock runs while the computer sleeps, and
            // waking up is not a worker that hangs.
            left -= (self.now)().duration_since(before).min(step);

            match received {
                Received::Message(FromWorker::Ready { build }, _) if !self.greeted => {
                    if build != self.build {
                        let expected = self.build.clone();
                        return Err(self.lose(WorkerError::WrongBuild {
                            expected,
                            found: build,
                        }));
                    }
                    self.greeted = true;
                }
                Received::Message(FromWorker::Part { id: of, payload }, body)
                    if self.greeted && of == id =>
                {
                    if on_part(Message { payload, body }).is_break() {
                        return Ok(Waited::Stopped);
                    }
                }
                Received::Message(FromWorker::End { id: of, payload }, body)
                    if self.greeted && of == id =>
                {
                    return Ok(Waited::End(Message { payload, body }));
                }
                Received::Message(..) => {
                    let detail = "an answer nobody asked for".into();
                    return Err(self.lose(WorkerError::Garbled { detail }));
                }
                Received::Nothing if left.is_zero() => {
                    return Err(self.lose(WorkerError::Hung { after: deadline }));
                }
                Received::Nothing => {}
                Received::Garbled(detail) => {
                    return Err(self.lose(WorkerError::Garbled { detail }));
                }
                Received::Ended(detail) => {
                    return Err(self.lose(WorkerError::Crashed { detail }));
                }
            }
        }
    }

    fn lose(&mut self, error: WorkerError) -> WorkerError {
        self.link.kill();
        self.lost = true;
        error
    }
}

fn job(id: u64, message: &Message) -> ToWorker {
    ToWorker::Job {
        id,
        payload: message.payload.clone(),
    }
}
