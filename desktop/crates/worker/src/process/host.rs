//! The side that runs in the child.

use std::io::{self, BufReader, Read, Write};
use std::ops::ControlFlow;
use std::panic::{self, AssertUnwindSafe};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::{process, thread};

use serde::Serialize;

use super::system::{claim_stdout, leave};
use super::{FromWorker, Message, ToWorker, WorkerError, wire};

/// Answers the jobs of the app until it closes stdin, and never returns.
///
/// Call it first thing in `main`. `handle` gets the opening message first, then the jobs, one at a
/// time, and its result is the last answer to each. `build` is the one of
/// [`Program::build`](super::Program::build).
///
/// What the process writes to stderr goes to the log of the app, so it must hold no text of the
/// user. A panic prints where it happened and not its message, which may quote a string.
pub fn serve(
    build: &str,
    mut handle: impl FnMut(Message, &mut Reply<'_>) -> Result<Message, WorkerError>,
) -> ! {
    panic::set_hook(Box::new(|info| {
        if let Some(at) = info.location() {
            report(&format!("panicked at {at}"));
        }
    }));
    let served = claim_stdout().and_then(|output| {
        // The app went away, or does not want this worker any more. A job in progress is not a
        // reason to stay.
        let closed = |result: io::Result<()>| match result {
            Ok(()) => leave(0),
            Err(error) => {
                report(&format!("cannot read from the app: {error}"));
                leave(1)
            }
        };
        let run = || serve_over(io::stdin(), output, build, closed, &mut handle);
        // Caught only to leave without the exit handlers.
        panic::catch_unwind(AssertUnwindSafe(run))
            .unwrap_or_else(|_| Err(io::Error::other("the handler panicked")))
    });
    if let Err(error) = &served {
        report(&format!("the worker ends: {error}"));
    }
    leave(i32::from(served.is_err()))
}

/// There is nobody to tell when stderr itself fails.
fn report(line: &str) {
    let pid = process::id();
    writeln!(io::stderr(), "ERROR worker {pid}: {line}").ok();
}

/// The way to answer a job before it ends.
pub struct Reply<'a> {
    id: u64,
    output: &'a mut dyn Write,
    stop: &'a Stop,
}

impl Reply<'_> {
    /// Sends one part, and waits while the app is behind. `Break` means nobody wants the rest.
    pub fn part(&mut self, payload: &impl Serialize, body: Vec<u8>) -> ControlFlow<()> {
        if self.stop.is_asked() {
            return ControlFlow::Break(());
        }
        let sent = Message::new(payload, body).and_then(|message| {
            let id = self.id;
            let payload = message.payload;
            send(
                self.output,
                &FromWorker::Part { id, payload },
                &message.body,
            )
            .map_err(|error| WorkerError::Unsendable {
                detail: error.to_string(),
            })
        });
        match sent {
            Ok(()) => ControlFlow::Continue(()),
            Err(error) => {
                report(&error.to_string());
                ControlFlow::Break(())
            }
        }
    }

    /// Calls `action` when this job is cancelled, from another thread. At once if it already was.
    pub fn on_cancel(&self, action: impl Fn() + Send + 'static) {
        self.stop.on_ask(Box::new(action));
    }
}

type Action = Box<dyn Fn() + Send>;

/// Whether one job was cancelled, and what to do then.
#[derive(Default)]
struct Stop(Mutex<StopState>);

#[derive(Default)]
struct StopState {
    asked: bool,
    action: Option<Action>,
}

impl Stop {
    fn ask(&self) {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        state.asked = true;
        if let Some(action) = &state.action {
            action();
        }
    }

    fn is_asked(&self) -> bool {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).asked
    }

    fn on_ask(&self, action: Action) {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if state.asked {
            action();
        }
        state.action = Some(action);
    }
}

struct Incoming {
    id: u64,
    message: Message,
    stop: Arc<Stop>,
}

/// [`serve`] over any pair of streams. `closed` runs on the thread that reads, when it cannot read
/// any more.
fn serve_over(
    input: impl Read + Send + 'static,
    mut output: impl Write,
    build: &str,
    closed: impl FnOnce(io::Result<()>) + Send + 'static,
    handle: &mut dyn FnMut(Message, &mut Reply<'_>) -> Result<Message, WorkerError>,
) -> io::Result<()> {
    let (jobs, queue) = mpsc::channel();
    // Reading has a thread so that the app can write, cancel and close during a job.
    thread::Builder::new()
        .name("worker-input".into())
        .spawn(move || closed(read_jobs(input, &jobs)))?;
    let build = build.to_owned();
    send(&mut output, &FromWorker::Ready { build }, &[])?;
    answer_jobs(&queue, &mut output, handle)
}

fn read_jobs(input: impl Read, jobs: &Sender<Incoming>) -> io::Result<()> {
    let mut input = BufReader::new(input);
    let mut current: Option<(u64, Arc<Stop>)> = None;
    while let Some((envelope, body)) = wire::read(&mut input)? {
        match envelope {
            ToWorker::Job { id, payload } => {
                let stop = Arc::new(Stop::default());
                current = Some((id, Arc::clone(&stop)));
                let message = Message { payload, body };
                if jobs.send(Incoming { id, message, stop }).is_err() {
                    break;
                }
            }
            // A cancel may cross the end of its job, and then it is for nobody.
            ToWorker::Cancel { id } => {
                if let Some((_, stop)) = current.as_ref().filter(|(job, _)| *job == id) {
                    stop.ask();
                }
            }
        }
    }
    Ok(())
}

fn answer_jobs(
    queue: &Receiver<Incoming>,
    output: &mut dyn Write,
    handle: &mut dyn FnMut(Message, &mut Reply<'_>) -> Result<Message, WorkerError>,
) -> io::Result<()> {
    for Incoming { id, message, stop } in queue {
        let mut reply = Reply {
            id,
            output: &mut *output,
            stop: &stop,
        };
        let last = handle(message, &mut reply).map_err(io::Error::other)?;
        let payload = last.payload;
        send(output, &FromWorker::End { id, payload }, &last.body)?;
    }
    Ok(())
}

fn send(output: &mut dyn Write, envelope: &FromWorker, body: &[u8]) -> io::Result<()> {
    output.write_all(&wire::encode(envelope, body)?)?;
    output.flush()
}
