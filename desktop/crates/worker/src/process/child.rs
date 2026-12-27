//! The pipes and the life of one child process.

use std::io::{self, BufReader, Read, Write};
use std::process::{Child, ExitStatus};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender};
use std::thread;
use std::time::{Duration, Instant};

use super::stderr::StderrDrain;
use super::{FromWorker, Link, Received, ToWorker, WorkerError, wire};

/// Answers read ahead of the caller. Past these the pipe fills, and then the worker waits: that is
/// what keeps a fast engine from filling the memory.
const READ_AHEAD: usize = 8;
/// What a worker gets to leave after its stdin closes, and to disappear after it was killed.
const EXIT_GRACE: Duration = Duration::from_secs(2);
/// What the last lines of stderr get to arrive once the output closed.
const LAST_WORDS: Duration = Duration::from_secs(1);

type Answer = io::Result<(FromWorker, Vec<u8>)>;

/// A child process and the three threads on its pipes. The threads end with the pipes.
pub(super) struct ChildLink {
    child: Child,
    /// Closing it closes the stdin of the child, which is how it is told to leave.
    frames: Option<Sender<Vec<u8>>>,
    answers: Receiver<Answer>,
    stderr: StderrDrain,
}

impl ChildLink {
    pub(super) fn new(mut child: Child) -> io::Result<Self> {
        let pipes = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let (frames, to_write) = mpsc::channel();
        let (read, answers) = mpsc::sync_channel(READ_AHEAD);
        let (stderr, drain) = StderrDrain::new();
        // Built before the threads, so that failing to start one still ends the child.
        let link = Self {
            child,
            frames: Some(frames),
            answers,
            stderr,
        };
        let (Some(stdin), Some(stdout), Some(errors)) = pipes else {
            return Err(io::Error::other("the child has no pipes"));
        };
        spawn("worker-stdin", move || write_frames(stdin, &to_write))?;
        spawn("worker-stdout", move || read_answers(stdout, &read))?;
        spawn("worker-stderr", move || drain.run(errors))?;
        tracing::debug!(pid = link.child.id(), "started a worker");
        Ok(link)
    }

    fn exit_detail(&mut self) -> String {
        let last_words = self.stderr.last_lines(LAST_WORDS);
        let status = match self.wait_exit(EXIT_GRACE) {
            Some(status) => status.to_string(),
            None => {
                self.kill();
                "closed its output and stayed".into()
            }
        };
        tracing::error!(pid = self.child.id(), %status, last_words, "a worker ended by itself");
        status
    }

    fn wait_exit(&mut self, patience: Duration) -> Option<ExitStatus> {
        // The standard library has no wait with a limit.
        const STEP: Duration = Duration::from_millis(5);
        let deadline = Instant::now() + patience;
        loop {
            match self.child.try_wait() {
                Ok(Some(status)) => return Some(status),
                Ok(None) if Instant::now() < deadline => thread::sleep(STEP),
                Ok(None) => return None,
                Err(error) => {
                    tracing::warn!(%error, "cannot tell whether a worker ended");
                    return None;
                }
            }
        }
    }
}

impl Link for ChildLink {
    fn send(&mut self, envelope: &ToWorker, body: &[u8]) -> Result<(), WorkerError> {
        let frame = wire::encode(envelope, body).map_err(|error| WorkerError::Unsendable {
            detail: error.to_string(),
        })?;
        if let Some(frames) = &self.frames
            && frames.send(frame).is_err()
        {
            tracing::debug!("a worker closed its stdin");
        }
        Ok(())
    }

    fn receive(&mut self, patience: Duration) -> Received {
        match self.answers.recv_timeout(patience) {
            Ok(Ok((envelope, body))) => Received::Message(envelope, body),
            Ok(Err(error)) if error.kind() == io::ErrorKind::UnexpectedEof => {
                Received::Ended(self.exit_detail())
            }
            Ok(Err(error)) => Received::Garbled(error.to_string()),
            Err(RecvTimeoutError::Timeout) => Received::Nothing,
            Err(RecvTimeoutError::Disconnected) => Received::Ended(self.exit_detail()),
        }
    }

    fn kill(&mut self) {
        self.frames = None;
        // It fails for a child that already ended, which is what was wanted.
        if let Err(error) = self.child.kill() {
            tracing::debug!(%error, "a worker was already gone");
        }
        if self.wait_exit(EXIT_GRACE).is_none() {
            let pid = self.child.id();
            tracing::error!(pid, "a worker is still there after being killed");
        }
    }
}

impl Drop for ChildLink {
    fn drop(&mut self) {
        self.frames = None;
        if self.wait_exit(EXIT_GRACE).is_none() {
            let pid = self.child.id();
            tracing::warn!(pid, "a worker did not leave by itself");
            self.kill();
        }
    }
}

fn spawn(name: &str, body: impl FnOnce() + Send + 'static) -> io::Result<()> {
    thread::Builder::new().name(name.into()).spawn(body)?;
    Ok(())
}

/// Writing has a thread because a child that does not read would hold the caller past any deadline.
fn write_frames(mut stdin: impl Write, frames: &Receiver<Vec<u8>>) {
    for frame in frames {
        if let Err(error) = stdin.write_all(&frame).and_then(|()| stdin.flush()) {
            tracing::debug!(%error, "a worker does not read any more");
            break;
        }
    }
}

fn read_answers(stdout: impl Read, answers: &SyncSender<Answer>) {
    let mut stdout = BufReader::new(stdout);
    while let Some(answer) = wire::read(&mut stdout).transpose() {
        let last = answer.is_err();
        if answers.send(answer).is_err() || last {
            break;
        }
    }
}
