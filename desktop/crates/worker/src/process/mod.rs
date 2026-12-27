//! One child process that does one job at a time, and answers in as many parts as it likes.
//!
//! In the app, a [`Supervisor`] starts the child when there is something to do, sends it an opening
//! message (what to load), then jobs. It gives each job a deadline, asks a cancelled job to stop and
//! kills the child if it does not, starts another after a crash and ends an idle one.
//!
//! In the child, [`serve`] reads the jobs and hands them to a function. The child leaves as soon as
//! its stdin closes, even in the middle of a job, so it does not outlive the app.
//!
//! A [`Message`] is JSON plus raw bytes. Text of the user belongs in the bytes: they never show in
//! an error or in debug output.

mod child;
mod error;
mod host;
mod link;
mod message;
mod program;
mod stderr;
mod supervisor;
mod system;
mod wire;
mod worker;

#[cfg(test)]
mod tests;

pub use error::WorkerError;
pub use host::{Reply, serve};
pub use link::{Launcher, Link, Received};
pub use message::Message;
pub use program::Program;
pub use supervisor::{Limits, Now, Supervisor};
pub use wire::{FromWorker, ToWorker};
pub use worker::Job;
