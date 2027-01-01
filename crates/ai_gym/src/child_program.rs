//! Programs that the gym starts: each can be ended with its children, and none can make the gym
//! wait longer than it is told to (design §2.5, §2.6).

use std::io::{self, Read};
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::sync::mpsc::{Receiver, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

/// Time limit of the `kill` program.
#[cfg(unix)]
const KILL_TIME_LIMIT: Duration = Duration::from_secs(5);
/// First pause between two looks at a running program.
const SHORTEST_PAUSE: Duration = Duration::from_millis(1);
/// Longest pause between two looks at a running program.
const LONGEST_PAUSE: Duration = Duration::from_millis(50);

/// Why a program gave no output.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ProgramFailure {
    /// The system could not start it or read from it.
    #[error("cannot be run: {0}")]
    System(#[from] io::Error),
    /// It was ended because it did not finish in time.
    #[error("did not finish within its time limit of {} s and was ended", .0.as_secs_f64())]
    PassedLimit(Duration),
}

/// Runs `command` to its end, whether or not it succeeds, and returns what it wrote. A program that
/// is not finished after `time_limit` is ended, on Unix with its whole process group.
///
/// The program counts as finished when it has ended and its output streams are closed. Both streams
/// are read while it runs.
///
/// # Errors
///
/// Returns [`ProgramFailure`] when the program cannot be run or passed the limit.
pub(crate) fn run_within(
    command: &mut Command,
    time_limit: Duration,
) -> Result<Output, ProgramFailure> {
    let start = Instant::now();
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    lead_own_group(command);
    let mut child = command.spawn()?;
    let finished = finish_within(&mut child, start, time_limit);
    if finished.is_err() {
        end_with_children(child);
    }
    finished
}

/// Waits until `child`, which was started at `start`, has ended and its output is read.
fn finish_within(
    child: &mut Child,
    start: Instant,
    time_limit: Duration,
) -> Result<Output, ProgramFailure> {
    let output = read_in_background(child.stdout.take())?;
    let diagnostics = read_in_background(child.stderr.take())?;
    let passed_limit = || ProgramFailure::PassedLimit(time_limit);
    let receive = |stream: Receiver<io::Result<Vec<u8>>>| {
        stream
            .recv_timeout(time_left(start, time_limit))
            .map_err(|_| passed_limit())?
            .map_err(ProgramFailure::System)
    };
    let (stdout, stderr) = (receive(output)?, receive(diagnostics)?);
    // The program is waited for last. Until then its number cannot belong to another process, so
    // the group that is ended after a passed limit is surely its own.
    let status = wait_within(child, start, time_limit)?.ok_or_else(passed_limit)?;
    Ok(Output {
        status,
        stdout,
        stderr,
    })
}

/// Reads `stream` to its end on a thread of its own, which hands over everything at once.
fn read_in_background(
    stream: Option<impl Read + Send + 'static>,
) -> io::Result<Receiver<io::Result<Vec<u8>>>> {
    let mut stream =
        stream.ok_or_else(|| io::Error::other("a stream of the process is missing"))?;
    let (sender, receiver) = sync_channel(1);
    start_thread(move || {
        let mut content = Vec::new();
        let read = stream.read_to_end(&mut content).map(|_| content);
        // Nobody waits for the output of a program that passed its limit.
        let _ = sender.send(read);
    })?;
    Ok(receiver)
}

/// Waits until `child` has ended, or returns `None` when `time_limit` has passed since `start`.
fn wait_within(
    child: &mut Child,
    start: Instant,
    time_limit: Duration,
) -> io::Result<Option<ExitStatus>> {
    let mut pause = SHORTEST_PAUSE;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        let time_left = time_left(start, time_limit);
        if time_left.is_zero() {
            return Ok(None);
        }
        thread::sleep(pause.min(time_left));
        pause = pause.saturating_mul(2).min(LONGEST_PAUSE);
    }
}

/// Returns what is left of `time_limit`, which began at `start`.
pub(crate) fn time_left(start: Instant, time_limit: Duration) -> Duration {
    time_limit.saturating_sub(start.elapsed())
}

/// Ends `child` and, on Unix, the process group that it leads. It waits neither for the streams of
/// the processes nor for the processes themselves. Nobody may have waited for `child` with success
/// before.
pub(crate) fn end_with_children(child: Child) {
    // The group goes first: its number is reserved until its leader has been waited for.
    end_group(child.id());
    end_alone(child);
}

/// Ends the process of `child` and leaves the wait for it to another thread.
fn end_alone(mut child: Child) {
    let _ = child.kill();
    let _ = start_thread(move || {
        let _ = child.wait();
    });
}

/// Starts a thread that nobody waits for.
///
/// # Errors
///
/// Returns the system's error when it cannot start the thread.
pub(crate) fn start_thread(work: impl FnOnce() + Send + 'static) -> io::Result<()> {
    thread::Builder::new().spawn(work).map(drop)
}

/// Makes the process of `command` the leader of a process group of its own.
#[cfg(unix)]
pub(crate) fn lead_own_group(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    command.process_group(0);
}

/// Leaves `command` as it is: process groups exist only on Unix (design §2.5).
#[cfg(not(unix))]
pub(crate) fn lead_own_group(_command: &mut Command) {}

/// Ends every process of the group that the process `leader` leads, with the system's `kill`.
#[cfg(unix)]
fn end_group(leader: u32) {
    let start = Instant::now();
    let started = Command::new("kill")
        .args(["-KILL", "--", &format!("-{leader}")])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    if let Ok(mut kill) = started
        && !matches!(wait_within(&mut kill, start, KILL_TIME_LIMIT), Ok(Some(_)))
    {
        end_alone(kill);
    }
}

/// Does nothing: outside Unix only the program's own process can be ended (design §3.1).
#[cfg(not(unix))]
fn end_group(_leader: u32) {}
