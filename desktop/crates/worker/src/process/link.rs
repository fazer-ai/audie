use std::time::Duration;

use super::{FromWorker, ToWorker, WorkerError};

/// Starts a worker.
pub trait Launcher: Send {
    fn launch(&mut self) -> Result<Box<dyn Link>, WorkerError>;

    /// What the worker must say it is in its first message.
    fn build(&self) -> &str;
}

/// A running worker, seen from the app. Dropping it ends the worker, and returns once it is gone.
pub trait Link: Send {
    /// Queues one message and returns at once. A worker that is gone shows in
    /// [`receive`](Self::receive).
    fn send(&mut self, envelope: &ToWorker, body: &[u8]) -> Result<(), WorkerError>;

    /// Waits up to `patience` for the next message.
    fn receive(&mut self, patience: Duration) -> Received;

    /// Ends the worker without asking.
    fn kill(&mut self);
}

pub enum Received {
    Message(FromWorker, Vec<u8>),
    /// Nothing came in time.
    Nothing,
    /// The output is not the protocol, and nothing after this can be read.
    Garbled(String),
    /// The worker ended, and how.
    Ended(String),
}
