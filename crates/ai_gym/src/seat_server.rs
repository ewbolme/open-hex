//! Serves an in-process seat over the protocol of design §2.5: the other end of
//! [`crate::ProcessSeat`].

use std::io::{self, BufRead, Write};

use crate::in_process_seat::InProcessSeat;
use crate::protocol::{Answer, Line, Request, parse_message, read_line, write_message};
use crate::seat::{Seat, SeatFault, SeatFaultKind};

/// How a served conversation ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ServiceEnd {
    /// The seat was stopped, or its input ended.
    Stopped,
    /// The seat reported a failure, after which it is of no more use.
    Failed,
}

/// Answers the requests from `requests` with `seat` until it is stopped, its input ends or it
/// has reported a failure.
///
/// # Errors
///
/// Returns the error of a stream.
pub(crate) fn serve(
    seat: &mut InProcessSeat,
    requests: &mut impl BufRead,
    answers: &mut impl Write,
) -> io::Result<ServiceEnd> {
    loop {
        let request = match read_line(requests)? {
            Line::End => return Ok(ServiceEnd::Stopped),
            Line::TooLong => Err("a request is longer than 64 MiB".to_owned()),
            Line::Complete(line) => parse_message(&line),
        };
        let answer = match request {
            Ok(Request::Stop) => return Ok(ServiceEnd::Stopped),
            Ok(Request::Hello { .. }) => Ok(greeting(seat)),
            Ok(Request::Observe { steps }) => seat
                .observe(&steps)
                .map(|state_hash| Answer::Observed { state_hash }),
            Ok(Request::Play) => seat.play_power_turn().map(|turn| Answer::Played {
                steps: turn.steps,
                diagnostics: turn.diagnostics.into(),
                state_hash: turn.state_hash,
            }),
            Err(problem) => Err(SeatFault::new(SeatFaultKind::Protocol, problem)),
        };
        match answer {
            Ok(answer) => write_message(answers, &answer)?,
            Err(fault) => {
                write_message(answers, &failure(fault))?;
                return Ok(ServiceEnd::Failed);
            }
        }
    }
}

/// Builds the answer to `hello`.
fn greeting(seat: &InProcessSeat) -> Answer {
    let description = seat.describe();
    Answer::Ready {
        protocol: description.protocol,
        ai_version: description.ai_version,
        scenario_bundle_hash: description.scenario_bundle_hash,
        state_hash: description.state_hash,
    }
}

/// Builds the answer that reports `fault`. Without a code of the AI the kind serves as the code,
/// which for an overstep is the code that the protocol reserves for it.
fn failure(fault: SeatFault) -> Answer {
    Answer::Failed {
        code: fault.code.unwrap_or_else(|| format!("{:?}", fault.kind)),
        message: fault.message,
        steps: fault.steps,
    }
}
