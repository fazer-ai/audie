//! The stderr of the child, which goes to the log.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// A failed assertion in native code prints a line and then a backtrace.
const KEPT_LINES: usize = 40;
/// Longer lines are cut in pieces, so output with no line end does not grow in memory.
const MAX_LINE: u64 = 8 << 10;

type Lines = Arc<Mutex<VecDeque<String>>>;

/// The side of the app: the last lines, for the log of a crash.
pub(super) struct StderrDrain {
    lines: Lines,
    ended: Receiver<()>,
}

/// The side of the thread that reads.
pub(super) struct StderrReader {
    lines: Lines,
    /// Dropped with the reader, which is what tells the other side it ended.
    _ended: Sender<()>,
}

impl StderrDrain {
    pub(super) fn new() -> (Self, StderrReader) {
        let lines = Lines::default();
        let (reading, ended) = mpsc::channel();
        let reader = StderrReader {
            lines: Arc::clone(&lines),
            _ended: reading,
        };
        (Self { lines, ended }, reader)
    }

    /// The last lines, after giving the final ones up to `patience` to arrive.
    pub(super) fn last_lines(&self, patience: Duration) -> String {
        // Always an error: nothing is ever sent, the other side only goes away. A program the worker
        // started may hold the pipe open, hence the limit.
        self.ended.recv_timeout(patience).ok();
        let lines = self.lines.lock().unwrap_or_else(PoisonError::into_inner);
        Vec::from_iter(lines.iter().map(String::as_str)).join("\n")
    }
}

impl StderrReader {
    /// Reads to the end. Something must, because a full pipe stops the worker.
    pub(super) fn run(self, stderr: impl Read) {
        let mut stderr = BufReader::new(stderr);
        let mut line = Vec::new();
        // By bytes: native code writes paths in whatever encoding it has.
        while let Ok(1..) = stderr.by_ref().take(MAX_LINE).read_until(b'\n', &mut line) {
            let text = String::from_utf8_lossy(&line).trim_end().to_owned();
            line.clear();
            forward(&text);
            let mut lines = self.lines.lock().unwrap_or_else(PoisonError::into_inner);
            if lines.len() == KEPT_LINES {
                lines.pop_front();
            }
            lines.push_back(text);
        }
    }
}

/// Logs a line at the level it starts with, which is how `tracing-subscriber` writes one with no
/// time and no colour. Output of native code has none, and goes to debug.
fn forward(line: &str) {
    const TARGET: &str = "worker";
    let (level, rest) = line.trim_start().split_once(' ').unwrap_or_default();
    match level {
        "ERROR" => tracing::error!(target: TARGET, "{rest}"),
        "WARN" => tracing::warn!(target: TARGET, "{rest}"),
        "INFO" => tracing::info!(target: TARGET, "{rest}"),
        "TRACE" => tracing::trace!(target: TARGET, "{rest}"),
        "DEBUG" => tracing::debug!(target: TARGET, "{rest}"),
        _ => tracing::debug!(target: TARGET, "{line}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_last_lines_whatever_their_encoding() {
        let mut output = Vec::new();
        for n in 0..100 {
            output.extend(format!("line {n}\r\n").into_bytes());
        }
        output.extend(b"caf\xe9: assertion failed");
        let (drain, reader) = StderrDrain::new();
        reader.run(output.as_slice());
        let last = drain.last_lines(Duration::ZERO);
        assert_eq!(last.lines().count(), KEPT_LINES);
        assert!(last.starts_with("line 61\nline 62\n"), "{last}");
        assert!(last.ends_with("caf\u{fffd}: assertion failed"), "{last}");
    }

    #[test]
    fn output_with_no_line_end_is_cut() {
        let (drain, reader) = StderrDrain::new();
        reader.run([b'x'; 20_000].as_slice());
        assert_eq!(drain.last_lines(Duration::ZERO).lines().count(), 3);
    }
}
