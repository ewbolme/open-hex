//! The process of a seat and its streams. No call here waits longer than it is told to, whatever
//! the process does (design §2.5).

use std::ffi::OsStr;
use std::io::{self, BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, channel, sync_channel};
use std::time::Duration;

use crate::child_program::{end_with_children, lead_own_group, start_thread};
use crate::protocol::{Line, Request, read_line, write_message};
use crate::standard_error::report;

/// Longest piece of a seat's standard error that is passed on as one line.
const MAX_DIAGNOSTIC_LINE_BYTES: u64 = 16 * 1024;

/// A running seat program. Dropping it ends the process with all its children.
pub(super) struct SeatProcess {
    /// The process; taken when it is ended.
    child: Option<Child>,
    /// Requests for the thread that writes them. Dropping it closes the seat's input.
    requests: Option<Sender<Request>>,
    /// Lines from the thread that reads them.
    lines: Receiver<Line>,
}

/// Why no line came.
pub(super) enum NoLine {
    /// The time limit passed.
    Timeout,
    /// The process ended, or closed its output.
    Ended,
}

impl SeatProcess {
    /// Starts `program` with `arguments`. What it writes to its standard error is passed through
    /// with `entry_name` before each line.
    ///
    /// # Errors
    ///
    /// Returns the system's error when the program or a thread for its streams cannot be started.
    pub(super) fn start<Argument: AsRef<OsStr>>(
        entry_name: &str,
        program: &Path,
        arguments: &[Argument],
    ) -> io::Result<Self> {
        let mut command = Command::new(std::path::absolute(program)?);
        command
            .args(arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        lead_own_group(&mut command);
        let mut child = command.spawn()?;
        let streams = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let (request_sender, request_receiver) = channel();
        // The reader waits after one line, so that a seat that floods its output fills its pipe
        // and not the memory of the referee.
        let (line_sender, line_receiver) = sync_channel(1);
        let process = Self {
            child: Some(child),
            requests: Some(request_sender),
            lines: line_receiver,
        };
        let (Some(input), Some(output), Some(diagnostics)) = streams else {
            return Err(io::Error::other("a stream of the process is missing"));
        };
        let name = entry_name.to_owned();
        start_thread(move || write_requests(input, &request_receiver))?;
        start_thread(move || read_lines(output, &line_sender))?;
        start_thread(move || pass_diagnostics(diagnostics, &name))?;
        Ok(process)
    }

    /// Hands `request` to the seat without waiting until it is read. A seat that is gone is found
    /// out by the missing answer.
    pub(super) fn send(&self, request: Request) {
        if let Some(requests) = &self.requests {
            let _ = requests.send(request);
        }
    }

    /// Waits for the next line of the seat, for `time_left` at most.
    pub(super) fn next_line(&self, time_left: Duration) -> Result<Line, NoLine> {
        match self.lines.recv_timeout(time_left) {
            Ok(Line::End) | Err(RecvTimeoutError::Disconnected) => Err(NoLine::Ended),
            Ok(line) => Ok(line),
            Err(RecvTimeoutError::Timeout) => Err(NoLine::Timeout),
        }
    }

    /// Closes the seat's input once all requests are written.
    pub(super) fn close_input(&mut self) {
        self.requests = None;
    }

    /// Ends the process and its children. It does not wait for their streams, and the threads that
    /// serve those end by themselves when the streams close.
    pub(super) fn end(&mut self) {
        self.close_input();
        if let Some(child) = self.child.take() {
            end_with_children(child);
        }
    }
}

impl Drop for SeatProcess {
    fn drop(&mut self) {
        self.end();
    }
}

/// Writes every request until the seat stops reading or no more can come.
fn write_requests(mut input: ChildStdin, requests: &Receiver<Request>) {
    for request in requests {
        if write_message(&mut input, &request).is_err() {
            return;
        }
    }
}

/// Passes on each line of the seat until its output ends, breaks or has an overlong line.
fn read_lines(output: ChildStdout, lines: &SyncSender<Line>) {
    let mut output = BufReader::new(output);
    loop {
        let line = read_line(&mut output).unwrap_or(Line::End);
        let is_last = !matches!(line, Line::Complete(_));
        if lines.send(line).is_err() || is_last {
            return;
        }
    }
}

/// Passes the seat's standard error through with `entry_name` before each line.
fn pass_diagnostics(diagnostics: ChildStderr, entry_name: &str) {
    let mut diagnostics = BufReader::new(diagnostics);
    loop {
        let mut line = Vec::new();
        let read = diagnostics
            .by_ref()
            .take(MAX_DIAGNOSTIC_LINE_BYTES)
            .read_until(b'\n', &mut line);
        if !matches!(read, Ok(length) if length > 0) {
            return;
        }
        let text = String::from_utf8_lossy(&line);
        report(&format!("{entry_name}: {}", visible(text.trim_end())));
    }
}

/// Puts a space in place of every control character of `text` but the tab. They could overwrite the
/// entry's name on a terminal or imitate lines of the gym.
fn visible(text: &str) -> String {
    text.replace(
        |character: char| character.is_control() && character != '\t',
        " ",
    )
}
