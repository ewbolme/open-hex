//! The seat that is a program of its own and speaks the line protocol of design §2.5.

mod process;

use std::ffi::OsStr;
use std::path::Path;
use std::time::{Duration, Instant};

use turn_engine::ReplayStep;

use self::process::{NoLine, SeatProcess, time_left};
use crate::error::{GymError, GymErrorCode};
use crate::identity::SeatIdentity;
use crate::protocol::{Answer, Line, PROTOCOL_VERSION, Request, parse_message};
use crate::seat::{Seat, SeatDescription, SeatFault, SeatFaultKind, SeatTurn};

/// Longest code of a failed turn that a record keeps.
const MAX_CODE_LENGTH: usize = 64;
/// Code that a record holds in place of an unusable one.
const OTHER_CODE: &str = "Other";

/// Plays one side through a seat program. Dropping it ends the process without waiting on it.
pub struct ProcessSeat {
    /// What the seat said in its greeting, with the commits of its identity file.
    description: SeatDescription,
    /// The conversation with the process.
    conversation: Conversation,
}

/// Exchanges with a seat process, each under one time limit.
struct Conversation {
    /// The process.
    process: SeatProcess,
    /// Time limit of one exchange.
    turn_timeout: Duration,
}

impl ProcessSeat {
    /// Starts `program seat` for the entry `entry_name` and completes the `hello` exchange.
    ///
    /// `identity_file` lies beside a seat built from a revision and gives the description its two
    /// commits. `turn_timeout` is the time limit of each exchange.
    ///
    /// # Errors
    ///
    /// Returns `SeatStart` when the program cannot be started or does not complete the exchange.
    pub fn spawn(
        entry_name: impl Into<String>,
        program: &Path,
        identity_file: Option<&Path>,
        scenario_path: &Path,
        seed: u64,
        turn_timeout: Duration,
    ) -> Result<Self, GymError> {
        let refuse = |problem: String| {
            let message = format!("seat program {}: {problem}", program.display());
            GymError::new(GymErrorCode::SeatStart, message)
        };
        let identity = identity_file
            .map(SeatIdentity::load)
            .transpose()
            .map_err(refuse)?;
        let entry_name = entry_name.into();
        let seed = seed.to_string();
        let arguments: [&OsStr; 5] = [
            "seat".as_ref(),
            "--scenario".as_ref(),
            scenario_path.as_ref(),
            "--seed".as_ref(),
            seed.as_ref(),
        ];
        let process = SeatProcess::start(&entry_name, program, &arguments)
            .map_err(|error| refuse(format!("cannot be started: {error}")))?;
        let mut conversation = Conversation {
            process,
            turn_timeout,
        };
        let description = conversation
            .greet(entry_name, identity)
            .map_err(|fault| refuse(fault.message))?;
        Ok(Self {
            description,
            conversation,
        })
    }
}

impl Conversation {
    /// Completes the `hello` exchange and returns the description of the seat.
    fn greet(
        &mut self,
        entry_name: String,
        identity: Option<SeatIdentity>,
    ) -> Result<SeatDescription, SeatFault> {
        let hello = Request::Hello {
            protocol: PROTOCOL_VERSION,
        };
        let answer = self.exchange(hello)?;
        let Answer::Ready {
            protocol,
            ai_version,
            scenario_bundle_hash,
            state_hash,
        } = answer
        else {
            return Err(unexpected_answer("hello", &answer));
        };
        let (baseline_commit, entry_commit) = identity
            .map(|identity| (identity.baseline_commit, identity.entry_commit))
            .unzip();
        Ok(SeatDescription {
            entry_name,
            ai_version,
            scenario_bundle_hash,
            protocol,
            state_hash,
            baseline_commit,
            entry_commit,
        })
    }

    /// Sends `request` and reads the answer under one deadline. A seat that fails at this is of no
    /// more use, so its process is ended at once.
    fn exchange(&mut self, request: Request) -> Result<Answer, SeatFault> {
        let start = Instant::now();
        self.process.send(request);
        let time_left = match start.checked_add(self.turn_timeout) {
            Some(deadline) => time_left(deadline),
            None => self.turn_timeout,
        };
        let answer = match self.process.next_line(time_left) {
            Ok(Line::Complete(line)) => {
                parse_message(&line).map_err(|problem| (SeatFaultKind::Protocol, problem))
            }
            Ok(Line::TooLong) => Err((
                SeatFaultKind::Protocol,
                "a line is longer than 64 MiB".to_owned(),
            )),
            Ok(Line::End) | Err(NoLine::Ended) => Err((
                SeatFaultKind::Exited,
                "the process ended instead of answering".to_owned(),
            )),
            Err(NoLine::Timeout) => Err((
                SeatFaultKind::Timeout,
                format!(
                    "no complete exchange within {} s",
                    self.turn_timeout.as_secs_f64()
                ),
            )),
        };
        answer.map_err(|(kind, message)| {
            self.process.end();
            SeatFault::new(kind, message)
        })
    }
}

/// Builds the fault of an answer that belongs to another request than `request`.
fn unexpected_answer(request: &str, answer: &Answer) -> SeatFault {
    let answer_type = match answer {
        Answer::Ready { .. } => "ready",
        Answer::Observed { .. } => "observed",
        Answer::Played { .. } => "played",
        Answer::Failed { message, .. } => {
            let message = format!("the seat failed to answer {request}: {message}");
            return SeatFault::new(SeatFaultKind::Protocol, message);
        }
    };
    let message = format!("the seat answered {request} with {answer_type}");
    SeatFault::new(SeatFaultKind::Protocol, message)
}

/// Builds the fault of a failed turn from what the seat reported (design §2.5).
fn failed_turn(code: String, message: String, steps: Vec<ReplayStep>) -> SeatFault {
    let is_well_formed = (1..=MAX_CODE_LENGTH).contains(&code.len())
        && code
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
    let (kind, code, message) = match code.as_str() {
        "ForbiddenQuery" => (SeatFaultKind::ForbiddenQuery, None, message),
        "ForeignStep" => (SeatFaultKind::ForeignStep, None, message),
        _ if is_well_formed => (SeatFaultKind::AiError, Some(code), message),
        _ => (
            SeatFaultKind::AiError,
            Some(OTHER_CODE.to_owned()),
            format!("{message} (code of the seat: {code})"),
        ),
    };
    SeatFault {
        kind,
        message,
        code,
        steps,
    }
}

impl Seat for ProcessSeat {
    fn describe(&self) -> SeatDescription {
        self.description.clone()
    }

    fn observe(&mut self, steps: &[ReplayStep]) -> Result<String, SeatFault> {
        let request = Request::Observe {
            steps: steps.to_vec(),
        };
        match self.conversation.exchange(request)? {
            Answer::Observed { state_hash } => Ok(state_hash),
            Answer::Failed { code, message, .. } => Err(SeatFault::new(
                SeatFaultKind::Diverged,
                format!("{message} (code of the seat: {code})"),
            )),
            other => Err(unexpected_answer("observe", &other)),
        }
    }

    fn play_power_turn(&mut self) -> Result<SeatTurn, SeatFault> {
        match self.conversation.exchange(Request::Play)? {
            Answer::Played {
                steps,
                diagnostics,
                state_hash,
            } => Ok(SeatTurn {
                steps,
                diagnostics: diagnostics.into(),
                state_hash,
            }),
            Answer::Failed {
                code,
                message,
                steps,
            } => Err(failed_turn(code, message, steps)),
            other => Err(unexpected_answer("play", &other)),
        }
    }

    fn stop(&mut self) {
        self.conversation.process.send(Request::Stop);
        self.conversation.process.close_input();
    }
}
